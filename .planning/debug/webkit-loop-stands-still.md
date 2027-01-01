---
status: awaiting_ci
trigger: "a WKWebView page went silent after a volume change (STATE, RM-130): CI run 53057872477 and again 53146296465, both macos-26-intel, a_webview2_page_in_a_frame_plays_at_the_wallpaper_volume_with_its_sessions_at_full_level"
created: 2027-01-01T15:24:00.000Z
updated: 2027-01-01T20:00:00.000Z
---

## Current Focus

bug_class: race in WebKit at the end of a looping clip
hypothesis: WebKit seeks a looping element back to its start, and the player's pause at the end of the clip arrives after that seek; WebKit then never starts it again
test: `macos_page: loop` plays one tone of one second and then twelve, first by WebKit alone and then with Sucrose's script, and keeps every time one of them stood still for 0.4 s or more
expecting: no tone stands still for more than 8 s with the script, and with one tone the script changes nothing of the rounds
next_action: "compare the lines `WebKit alone` and `with the script` of push 6"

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

- checked: run 53161041161, the first fix (a `play()` when an element had not moved 250 ms after its jump), twelve tones at a time
  found: macos-latest 103 starts over in 20 s, none standing at the end; macos-26-intel 81 and one standing, macos-15-intel 92 and two standing. They stood at 0.000105, 0.000006 and 0 s, the same place in three looks 0.8 s apart
  implication: in two of them the player had begun its round and was paused after that, so the element had moved, by millionths of a second, and the first fix took it for playing. Only looking again and again tells it. The third was at 0 for 1.6 s: either it was only slow, or `play()` alone did not start it, hence the pause and start after two seconds

- checked: run 53174266354, the second fix (a look twice a second, `play()` after half a second to a second of standing, pause and start after two seconds)
  found: passed on the three Macs; the longest standstill 1637, 2159 and 1843 ms with twelve tones. With one tone the rounds of one second came every 1.7 to 2 s on macos-latest and macos-26-intel, with a standstill of about 0.43 s at 0.51 to 0.56 s in each, and macos-15-intel had five standstills of 1420 ms at 0
  implication: not known whether WebKit does that by itself, because nothing was measured without the script. A `play()` while the player is starting by itself may begin its start anew (1420 ms is close to one second of looking and the 0.4 to 0.6 s of a start). So the script waits longer now, and the check measures WebKit alone beside it

## Resolution

root_cause: WebKit's (see Evidence); read in its sources and in the page's own facts, not watched in a debugger.
fix: `LOOP_GOES_ON` in `sucrose-engine-webkit/src/host.rs`, in every frame before the page's own scripts: twice a second it looks at each element with `loop` that plays; one that has stood still for a second and a half to two gets `play()`, and one that still stands after three to three and a half a pause and a start, from the beginning where it stands at its end. Sucrose's own Video page (`<video loop>`) gets it too.
verification: pending
files_changed: [crates/sucrose-engine-webkit/src/host.rs, crates/sucrose-engine-webkit/tests/macos_page.rs, .github/workflows/rust.yml]
