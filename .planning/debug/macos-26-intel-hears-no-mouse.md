---
status: awaiting_recurrence
trigger: "CI run 53308972802, macos-26-intel, macOS engine tests (Round C): cef_feels_the_mouse_behind_the_desktop and a_press_on_a_window_stays_out_of_the_page_with_the_desktop_option: no a mousemove ... the page heard []"
created: 2027-01-02T16:00:00.000Z
updated: 2027-01-02T16:00:00.000Z
---

## Current Focus

bug_class: posted input that reaches no page, on one hosted image, now and then
hypothesis: for some minutes macOS gives the renderer's global monitor no event (or the window server drops what the fixture posts)
test: a renderer logs the first input the OS tells it ("the OS told the first input"), and a failed test prints the pointer's place, the program in front and the windows on screen, and takes a picture (`failed-<stage>.png`)
expecting: with the line in the renderer's log, the page or CEF is deaf; without it, and with the pointer where it was moved to, the monitor is; with the pointer elsewhere, the post was dropped
next_action: "none until it comes back; then read those lines in the engine evidence of the run"

## Symptoms

expected: the page hears each posted move
actual: nothing for 20 s in two tests 55 s apart, both with CEF; the third mouse test, on WKWebView, passed on the same machine 13 minutes later
reproduction: one of eight recorded runs of the test on this image (seven passed before it, 53119116036 to 53282671280); run 53241736049, which left no log, failed in the same step
started: not with a change: the code of the input is the one of the runs 53229126560, 53260748227 and 53282671280, which passed

## Evidence

- checked: the renderer's log of a_press_on_a_window...
  found: "raw input registered mouse=true", and no line for the press at a free place of the desktop, which every passing run has
  implication: the press reached neither the page nor Sucrose's own rule for presses, so it was lost before CEF
- checked: the same log of cef_feels_the_mouse... beside the one of run 53260748227
  found: the same lines up to the first move, in nearly the same times
  implication: nothing in the renderer's start is different

## Resolution

root_cause: not known
