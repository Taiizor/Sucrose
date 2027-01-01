---
status: awaiting_recurrence
trigger: "CI run 53174266354, macos-15-intel, the_screen_saver_pauses_the_wallpaper: renderers [92390] still ran 10 s after the service stopped"
created: 2027-01-01T19:30:00.000Z
updated: 2027-01-01T20:00:00.000Z
---

## Current Focus

bug_class: hang at the end of a process, seen once in the fifteen legs of the last five runs that reached this test
hypothesis: the end of libmpv's render context waits for a frame the window server does not take: the screen saver had just been ended and the session was locked
test: the desktop tests print a `sample` of a renderer that is still there 4 s after its service
expecting: the stack of the main thread and of `mpv-render`
next_action: "read the sample when a log says `still runs 4 s after the service stopped`, or a renderer log says `the engine did not let go in time`"

## Symptoms

expected: the renderer ends within a second of its service
actual: the last lines of its log are `the service closed the connection`, `the playing activity ended` and `playback ended reason=2 closing=true`; `the renderer stopped` never came. Everything the test asks of the screen saver rule had passed
reproduction: none
started: first seen in run 53174266354

## Evidence

- checked: `Player::drop` and `Presenter::stop` of `sucrose-engine-mpv`
  found: after `playback ended closing=true` come the join of the render thread, which frees mpv's render context with the GL context current, the join of the event thread and `mpv_terminate_destroy`; each has no limit
  implication: one of the three hung; the log does not say which

- checked: CI run 53189167584, macos-15-intel and macos-26-intel: five renderers with mpv that `the engine did not let go in time` ended
  found: macOS had a question for the microphone open, and no sound output of the Mac opened or closed (`.planning/phases/06-m5-macos/06-PROBE.md`, "The sound output and the microphone (06-72)"); one of them took a volume change eight minutes late, with `cannot get device latency` of mpv's Core Audio output before it
  implication: an engine that waits for Core Audio hangs at its end, and the limit of 8 s does its work. Run 53174266354 had no text for that question, so its one hang is not explained by this; a Core Audio that stood still for another reason would look the same

## Resolution

root_cause: not known
fix: a limit for the whole end, whatever the engine: 8 s after its loop has ended a renderer that is still there ends itself (`end_at_the_latest` in `apps/sucrose/src/render.rs`, `sucrose_platform::end_process`). On Windows the job object does that; on a Mac such a renderer would have stayed, with its last picture over the desktop.
verification: a unit test on every OS (`a_renderer_that_does_not_end_is_ended`); the hang itself was not seen again yet
files_changed: [apps/sucrose/src/render.rs, crates/sucrose-platform/src/unix.rs, crates/sucrose-platform/src/os_windows/job.rs, crates/sucrose-platform/src/lib.rs, apps/sucrose/tests/macos_desktop.rs]
