---
status: awaiting_recurrence
trigger: "CI run 53189167584, macos-26-intel, input_and_focus_*: input-focus-refused-general.png shows the page of input-focus-refused-wallpaper.png: 0.0000 changed"
created: 2027-01-01T22:20:00.000Z
updated: 2027-01-01T22:20:00.000Z
---

## Current Focus

bug_class: a window in full view that draws nothing after its first second
hypothesis: the display link that paces GPUI's drawing (`CADisplayLink` of the view) never fires, as gpui-pre-macos describes for a display that woke or reconnected (`rebuild_view_display_link`)
test: the Portal watches a page the service asks for (`apps/sucrose-portal/src/drawing.rs`): without a frame within 2 s it logs GPUI's own account of the window and tells the window once more that it is visible, which makes GPUI ask for a new link
expecting: `the window draws nothing although it is in view` with `frame_source` attached, active and not paused, then `the window draws again`
next_action: "read both lines in the Portal's log of the next macos-26-intel leg"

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

## Resolution

root_cause: not proven
fix: the watch above, on macOS alone in effect
verification: pending
files_changed: [apps/sucrose-portal/src/drawing.rs, apps/sucrose-portal/src/app.rs, crates/sucrose-platform/src/os_macos/window.rs, crates/sucrose-platform/src/lib.rs]
