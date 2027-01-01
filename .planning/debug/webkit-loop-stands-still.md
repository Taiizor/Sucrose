---
status: awaiting_ci
trigger: "a WKWebView page went silent after a volume change (STATE, RM-130): CI run 53057872477 and again 53146296465, both macos-26-intel, a_webview2_page_in_a_frame_plays_at_the_wallpaper_volume_with_its_sessions_at_full_level"
created: 2027-01-01T15:24:00.000Z
updated: 2027-01-01T17:45:00.000Z
---

## Current Focus

bug_class: race in WebKit at the end of a looping clip
hypothesis: WebKit seeks a looping element back to its start, and the player's pause at the end of the clip arrives after that seek; WebKit then never starts it again
test: `macos_page: loop` plays one tone of one second for 12 s and then twelve for 24 s in WKWebView with Sucrose's script, and keeps every time one of them stood still for 0.4 s or more
expecting: no tone stands still for more than 6 s
next_action: "read the lines of the three Macs in run 3 of push 5"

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

## Resolution

root_cause: WebKit's (see Evidence); read in its sources and in the page's own facts, not watched in a debugger.
fix: `LOOP_GOES_ON` in `sucrose-engine-webkit/src/host.rs`, in every frame before the page's own scripts: twice a second it looks at each element with `loop` that plays; one that stands still gets `play()`, and one that still stands two seconds later a pause and a start, from the beginning where it stands at its end. Sucrose's own Video page (`<video loop>`) gets it too.
verification: pending
files_changed: [crates/sucrose-engine-webkit/src/host.rs, crates/sucrose-engine-webkit/tests/macos_page.rs, .github/workflows/rust.yml]
