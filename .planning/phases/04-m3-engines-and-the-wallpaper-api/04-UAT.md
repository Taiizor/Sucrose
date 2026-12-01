---
status: testing
phase: 04-m3-engines-and-the-wallpaper-api
source: [04-VERIFICATION.md]
started: 2026-12-01T23:04:56.688Z
updated: 2026-12-01T23:48:46.701Z
---

## Current Test

number: 1
name: Stretch-square first placement: Use stretch-square on DISPLAY1 and read the 'wallpaper placed' lines
expected: |
  One rectangle [0, 0, 1920, 1080] (or the working area if that mode is chosen) and no 1032-high rectangle shortly before it
awaiting: user response

## Tests

### 1. Stretch-square first placement: Use stretch-square on DISPLAY1 and read the 'wallpaper placed' lines
expected: One rectangle [0, 0, 1920, 1080] (or the working area if that mode is chosen) and no 1032-high rectangle shortly before it
result: [pending]

### 2. 04-83 K1 and K2: re-confirm the four stretch modes and the Heavy pause with Fill on the built-in player with a described reply
expected: None centred, Fill stretched to the whole surface, Uniform centred with bars, Uniform to Fill covering; Heavy pause keeps the picture
result: [pending]

### 3. Finding F-91-1: Use a libVLC theme while another libVLC theme plays and watch the switch
expected: Decide: accept about 1 to 2 s of black before the new first frame (recorded, no seamless claim is made), or file it for /gsd-debug
result: [pending]

### 4. Carried findings from 04-39, 04-56 and 04-71: D13 occasional duplicate mousedown on web pages; CEF Heavy private bytes above Light; first editor window 4 px off; D5 a (no video theme with sound was available)
expected: Each either reproduced and filed for /gsd-debug, or accepted and recorded
result: [pending]

### 5. Decide on code review warnings WR-27 and WR-28 (both open, found by the incremental review of the gap round)
expected: Fix now (a small /gsd-quick each) or defer with the WR-02..WR-26 round
result: pass

### 6. Optional, low priority: the in-place LoadSource catch-up of WR-27, WR-29 and WR-31 on a real renderer. Start a Web theme on CEF or WebView2, edit one of its properties at once (the first editor flush creates the working copy while the renderer starts), then read the renderer log
expected: No 'the new source cannot be loaded, the renderer exits as a failed start' line and no renderer restart; where the catch-up ran, the line 'the source already plays, only its property set is applied' appears. The same edit on an mpv video theme keeps the video running.
result: [pending]

## Summary

total: 6
passed: 1
issues: 0
pending: 5
skipped: 0
blocked: 0

## Gaps
