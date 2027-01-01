---
status: awaiting_ci
trigger: "a WKWebView page went silent after a volume change (STATE, RM-130): CI run 53057872477 and again 53146296465, both macos-26-intel, a_webview2_page_in_a_frame_plays_at_the_wallpaper_volume_with_its_sessions_at_full_level"
created: 2027-01-01T15:24:00.000Z
updated: 2027-01-01T15:45:00.000Z
---

## Current Focus

bug_class: race in WebKit at the end of a looping clip
hypothesis: WebKit seeks a looping element back to its start, and the player's pause at the end of the clip arrives after that seek; WebKit then never starts it again
test: `macos_page: loop` plays twelve tones of one second for 20 s in WKWebView with Sucrose's script and counts the starts over, those that stood still 200 ms later and those of them that went on
expecting: no tone stands still at the end; where a line says that some stood still, as many went on
next_action: "read the line of the three Macs in run 2 of push 5"

## Symptoms

expected: a tone with `loop` is heard without end, louder or softer with the volume
actual: silent from some moment on; the picture of the page (8f9b2e7b) says: `paused false, ended false, seeking false, ready 4`, `position 0.000` from 3.5 s to 22.3 s, `seeking 1 times, last at 1.7 s`, `seeked 1 times, last at 1.8 s`. The volume changed at 3.5 s, after the page had fallen silent
reproduction: rare; two of more than twenty readings in CI, both on macos-26-intel

## Eliminated

- hypothesis: the change of the volume silences the page
  evidence: the page stood still 1.7 s before the change, and the page's level followed each change (1, 0.3, 1)
- hypothesis: Core Audio or the reader of the test is deaf
  evidence: the page's own position does not move, and the process closed its output about 6 s later

## Evidence

- checked: WebKit's sources (safari-7624-branch, main): `HTMLMediaElement::mediaPlayerTimeChanged`, `finishSeek`, `playInternal`, `updatePlayState`; `MediaPlayerPrivateAVFoundationObjC::{didEnd, seekToTargetInternal, platformPaused, timeControlStatusDidChange}`
  found: a loop is a seek to 0; after it `updatePlayState` starts the player only when `platformPaused()`, a cached state, says it is paused. A pause that arrives later changes that state and calls `mediaPlayerRateChanged`, which starts nothing
  implication: an element that plays by its own words stays where it is until somebody calls `play()`; `play()` on such an element goes through `updatePlayState` and starts the player, without an event for the page

## Resolution

root_cause: WebKit's (see Evidence); read in its sources and in the page's own facts, not watched in a debugger.
fix: `LOOP_GOES_ON` in `sucrose-engine-webkit/src/host.rs`, in every frame before the page's own scripts: an element with `loop` that has not moved 250 ms after the jump gets `play()`, up to eight times. Sucrose's own Video page (`<video loop>`) gets it too.
verification: pending
files_changed: [crates/sucrose-engine-webkit/src/host.rs, crates/sucrose-engine-webkit/tests/macos_page.rs, .github/workflows/rust.yml]
