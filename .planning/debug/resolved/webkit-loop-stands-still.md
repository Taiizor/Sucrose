---
status: resolved
trigger: "a WKWebView page went silent after a volume change (STATE, RM-130): CI run 53057872477 and again 53146296465, both macos-26-intel, a_webview2_page_in_a_frame_plays_at_the_wallpaper_volume_with_its_sessions_at_full_level"
created: 2027-01-01T15:24:00.000Z
updated: 2027-01-02T12:20:00.000Z
---

## Current Focus

bug_class: race in WebKit at the end of a looping clip
hypothesis: WebKit seeks a looping element back to its start, and the player's pause at the end of the clip arrives after that seek; WebKit then never starts it again
test: `macos_page: loop` plays one tone of one second by WebKit alone, then one and twelve with Sucrose's script, and keeps every time one of them stood still for 0.4 s or more
expecting: no tone stands still for more than 6 s with the script, none is sought without an end, and none that plays is paused
next_action: "none here; how a loop sounds on a real Mac is RM-130, and a page that starts its own loop over on macOS 15 is RM-168"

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

- checked: run 53209680868, the third form of the script (`play()` after a second and a half to two, pause and start after three to three and a half) beside WebKit alone, macos-latest
  found: one tone, WebKit alone: one round, then still at 0 for the remaining 9.6 s, `paused false, seeking false, ready 4`. One tone with the script: 4 rounds in 10 s, 1.4 s at the longest. Twelve tones, WebKit alone: 79 rounds in 16 s, 1.1 s at the longest. Twelve with the script: 55 rounds in 24 s (122 with the second form), standstills of 3 to 5 s, one of 8.0 s, so the check failed
  implication: the fault is WebKit's and comes with a single tone; the script is what keeps it going. The longer wait only lengthened the standstills, so the worry of the entry before was wrong and the second form is back. Why twelve tones that start by `autoplay` outside the document did not stall once is not known

- checked: run 53229126560, the second form again beside WebKit alone, the three Macs
  found: passed on all three. The longest standstill, WebKit alone with one tone: 443 ms (macos-latest), 1427 ms (macos-15-intel), 4220 ms (macos-26-intel); with the script and one tone: 813, 3047 and 833 ms; with twelve tones: 1603, 4252 and 2660 ms. No tone was still standing at the end
  implication: the script keeps every tone going within the 6 s the check allows. It does not remove the short standstills, which WebKit has without it too, and on macos-15-intel it was slower than WebKit alone in this run, so a loop may be heard with a gap of some seconds on a slow Mac without a GPU. How it sounds is for the real Mac (RM-130)

- checked: CI run 53260748227, macos-15-intel, the same script again
  found: one tone with the script stood at 0 for 6.6 s, sought 32 times in 12 s; in run 53241736049 WebKit alone had 39 seeks and 7.9 s
  implication: not a standing player but seeks that do not end, and the script leaves an element alone while it seeks

- checked: five probe runs (53269370071 to 53280600434; 06-PROBE.md, "Looping sounds in WKWebView (06-75)")
  found: a second fault, macOS 15's: WebKit takes the place after its seek for the length of the clip (its own log: `didEnd currentTime: 0.000027, seeking: false`). The sound plays on and its place stands. The script took that for a standing player and started the sound over after two seconds, in every round, and that brought the endless seeks in every run of one sound on macos-15
  implication: the "standstills" of 1.4 s at 0 in the entries above were whole rounds that played; the script made things worse on macOS 15. The player that truly stands is seen on macOS 26 with its length kept

- checked: CI run 53282671280, the new script (`564c16ba`) beside WebKit alone, the three Macs
  found: passed on all three, no needless pause in any case. One tone of a second with the script stood for 438 ms (macos-latest), 1432 ms (macos-15-intel) and 884 ms (macos-26-intel) at the longest, one of five seconds for 440, 5416 and 935 ms, twelve of a second for 2005, 3328 and 2054 ms; at most two seeks in one standstill
  implication: the 5.4 s on macos-15-intel are one whole round of five seconds that played with its length lost

## Resolution

root_cause: WebKit's (see Evidence); read in its sources and in the page's own facts, not watched in a debugger.
fix: `LOOP_GOES_ON` in `sucrose-engine-webkit/src/host.rs`, in every frame before the page's own scripts, looks twice a second at each element with `loop` that plays. One that stands still gets `play()`, and after two seconds a pause and a start. One that has lost its length is left to play; it is paused and started only where it is sought more often than its rounds can ask for, or not at all although its round has to be over. Every start waits for the end of the seek.
verification: probe run 53280600434 (30 runs of one sound, five machines: no endless seek, nothing paused) and CI run 53282671280 (the loop check green on the three Macs). Not covered: a page on macOS 15 that starts its own looping sound over can still lock macOS's player up (deferred-items.md)
files_changed: [crates/sucrose-engine-webkit/src/host.rs, crates/sucrose-engine-webkit/tests/macos_page.rs, .github/workflows/rust.yml]
