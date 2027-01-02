---
status: resolved
trigger: "CI run 53189167584, macos-26-intel, input_and_focus_*: input-focus-refused-general.png shows the page of input-focus-refused-wallpaper.png: 0.0000 changed"
created: 2027-01-01T22:20:00.000Z
updated: 2027-01-02T12:20:00.000Z
---

## Current Focus

bug_class: a window in full view that draws nothing after its first second
hypothesis: after the posted clicks of the engine tests macOS counts every later window of the job as covered (`NSWindow.occlusionState`), also one in full view; GPUI then stops its display link and WebKit its painting
test: the Portal watches a page the service asks for (`apps/sucrose-portal/src/drawing.rs`): without a frame within 2 s it logs GPUI's own account of the window and tells the window once more that it is visible, which makes GPUI ask for a new link
expecting: nothing of it while "Click wallpaper to reveal desktop" is off from the start of the job; else `the window draws nothing, the OS counts it as not in view`, or `although it is in view`
next_action: "none; a line `the window draws nothing` in a job log opens this again"

## Symptoms

expected: the picture shows the page the service asked for
actual: the service asked, the Portal answered `PortalRunning`, the main thread waits for events, the window is on screen at its place, and the picture stays as it was; the memory in the status bar still shows the dash of the first frame
reproduction: none here; three of the last four runs on macos-26-intel, never on another image
started: run 53146296465 (the allowed half), 53174266354 (both), 53189167584 (both); not in 53161041161

## Evidence

- checked: the samples of the Portal, 53189167584
  found: every thread idle
  implication: no hang; the frame is never asked for
- checked: `92cedc94`, which keeps macOS from moving the windows aside on a click on the wallpaper
  found: in, and the picture still did not change
  implication: the reason given for run 53174266354 was not the whole one

- checked: run 53209680868, macos-26-intel, with the watch in
  found: the Portal drew neither page and the watch said nothing, so GPUI held the window for not visible (a silent return then, a line now); from the engine tests on every picture has the darkened edge of the revealed desktop, and pages in WKWebView were white
  implication: the display link is not the fault, the word of macOS is
- checked: five probe runs of the revealed desktop (06-PROBE.md, "The revealed desktop (06-72)")
  found: windows made before and during it are called visible and drawn, on the three images
  implication: a person who reveals the desktop does not meet this; the state of the job was not reproduced

- checked: run 53229126560, macos-26-intel, with the setting off from the start of the job
  found: every picture shows its page, `wkwebview_plays_every_type_it_supports` passed, and the watch said nothing
  implication: fits the hypothesis and does not prove it; run 53161041161 was green without any of this

- checked: run 53241736049, macos-26-intel, the same code but for two comments, the setting off again
  found: "macOS engine tests (Round C)" failed after its usual 22 minutes, and the next step, which asks macOS about its display, never ended; the job ran out of its time and GitHub holds no log and no evidence of it, so the failed test is not known
  implication: nothing about this window; an image that stands still is open beside it

- checked: runs 53260748227 and 53282671280, macos-26-intel, the setting off from the start of the job
  found: both green, the tests that compare the pictures among them; no line `the window draws nothing`. The pictures of 53282671280 were looked at: each shows its page
  implication: three complete runs with the setting off, and in none of them a window stopped drawing; of the five runs before it four show it (53146296465 in its allowed half)

## Resolution

root_cause: not proven (see the hypothesis)
fix: the setting is off on the runners from the start of the job (rust.yml, "Keep the display on (macOS)"); the watch stays, for a display link that falls silent in a window in view
verification: CI runs 53229126560, 53260748227 and 53282671280, macos-26-intel green. The symptom is gone; the cause is not proven
files_changed: [apps/sucrose-portal/src/drawing.rs, apps/sucrose-portal/src/app.rs, crates/sucrose-platform/src/os_macos/window.rs, crates/sucrose-platform/src/lib.rs]
