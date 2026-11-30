---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 80
subsystem: engines-application
tags: [round-e, application-wallpaper, wapi-07, play-02, play-03, play-04, play-05, d-045, d-049, input, audio-session, heavy-pause]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "AppProcess, AppEngine, the test app and the Application lifecycle (04-78, 04-79), AudioController and the two-step Heavy pause (04-67, 04-74)"
provides:
  - "AudioController::for_application, application_level and AudioController::set_paused: the sessions of the renderer's process tree get the global volume (master) or level 0 (follower, sound-rule silence, pause), never a mute"
  - "sucrose_platform::app::{client_point, input_targets, input_messages, WM_MOUSEWHEEL} (pure, every OS) and AppProcess::{post_input, hide, show, is_shown}"
  - "AppEngine takes_input and forward_input, set_volume left to the sessions, set_paused (Light keeps the window, Heavy hides it, resume shows it); log lines application paused level=, application resumed"
  - "Four ignored desktop tests in apps/sucrose/tests/engines.rs (Duplicate sound, silenced level 0, input reaches the window, Heavy pause hides behind the picture)"
  - "FEATURES rows (Application, Global volume, the two sound rules, Mouse/keyboard forwarding, Pause / resume) and the D-049 amendment"
affects: [04-81]
plan_head_before: 0da64ab545ec6732bc31eeecedc9e07fc8645fa3
plan_head_after: b839ec0fdc27cecf447cb38d8faae306baf9d1a9
actuals:
  tokens: 32700
  tasks: 3
  commits: 4
tech-stack:
  added: []
  patterns:
    - "An Application's audio controller carries the volume on the program's sessions as a level in every state (0 included) and is told the pause by the renderer, so a program that cannot be paused from outside is silenced instead"
    - "The engine handle shares a small target (embedded window, surface rectangle, hidden flag) with its pump, so input and the Heavy hide run on the loop and IPC threads without a lock on the program"
key-files:
  created: []
  modified:
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/render/app.rs
    - apps/sucrose/src/render/audio.rs
    - apps/sucrose/tests/engines.rs
    - crates/sucrose-platform/src/app.rs
    - crates/sucrose-platform/src/os_windows/app.rs
    - crates/sucrose-platform/src/unsupported.rs
    - docs/FEATURES.md
    - docs/DECISIONS.md
key-decisions:
  - "An Application wallpaper's pause never touches its process: Light silences the program (level 0 on its sessions), Heavy also hides its window behind the held last picture (D-049 amended; the maintainer's confirmation is still to be obtained, the behaviour is reversible)"
  - "The wheel is posted as a real WM_MOUSEWHEEL (amount in the high word of wParam, screen position in lParam), not the legacy amount-as-lParam; input targets are narrowed to the embedded window and its first child"
requirements-completed: []
coverage:
  - id: D1
    description: "The program's sound follows the global volume through its process tree's sessions: the master at the Engine Volume, a Duplicate follower at level 0, one sound in Duplicate"
    requirement: PLAY-02
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/engines.rs#an_application_plays_at_the_global_volume_and_its_follower_is_silent"
        status: pass
      - kind: other
        ref: "cargo xtask audio-probe --label app-duplicate (audible_sessions=1)"
        status: pass
    human_judgment: false
  - id: D2
    description: "A silence of the sound rules is level 0 on the program's sessions and the level comes back; no session is muted; the program's own sessions never count as another application's sound"
    requirement: PLAY-03
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/engines.rs#a_silenced_application_is_set_to_level_zero_and_comes_back"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/render/audio.rs#a_program_under_a_renderer_is_part_of_the_service_tree_and_never_another_applications_sound"
        status: pass
    human_judgment: false
  - id: D3
    description: "Mouse and keyboard reach the program with the legacy messages at the position inside its surface, to the embedded window and its first child only"
    requirement: WAPI-07
    verification:
      - kind: unit
        ref: "crates/sucrose-platform/src/app.rs#mouse_events_are_the_legacy_messages_at_the_position_inside_the_surface"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/engines.rs#input_posted_to_an_application_reaches_its_window"
        status: pass
    human_judgment: true
    rationale: "Real mouse and keyboard on the desktop over DISPLAY1 were not exercised (no synthesized input from an agent); 04-81 A4 is the maintainer-visible proof"
  - id: D4
    description: "Pausing never suspends a process: Light silences, Heavy hides the window behind the held picture, the resume shows it again"
    requirement: PLAY-05
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/engines.rs#a_heavy_pause_hides_the_application_behind_its_picture"
        status: pass
    human_judgment: true
    rationale: "That the desktop shows the last picture and not black is a visual judgment (04-81 A6); the test proves a held frame of fraction 0.9997 and a hidden window"
duration: 17min
completed: 2026-11-30
status: complete
---

# Phase 4 Plan 80: Application input, sound rules and pause without suspension Summary

**An Application wallpaper now takes the legacy mouse and keyboard messages on its embedded window, follows the global volume and both sound rules as a level on its process tree's audio sessions (never a mute), and pauses without ever suspending a process: Light silences it, Heavy hides its window behind the held last picture.**

## Performance

- **Duration:** 17 min
- **Started:** 2026-11-30T19:19:50Z
- **Completed:** 2026-11-30T19:37:00Z
- **Tasks:** 3
- **Files modified:** 9

## Accomplishments

- Sound (Task 1, tracer): `AudioController::for_application` starts as a follower and gives the program's sessions `application_level` (the global volume for the master; 0 for a follower, a global volume of 0, which is how the two sound rules silence, and a pause). The renderer starts it for the Application engine; SetVolume and SetRole reach it; `stop` restores full level while the program still owns its sessions.
- Input (Task 2): pure `client_point`, `input_targets` and `input_messages` (every OS, tested first) and Windows `AppProcess::post_input` (PostMessageW, never SendMessage) to the embedded window and its first child. AppEngine takes input, so the renderer registers raw input and its existing filters decide (own rectangle, InputType, InputDesktop, keyboard-only focus click, no key while the surface has the keyboard focus). Nothing about an event is logged.
- Pause (Task 3): AppEngine `set_paused` hides the window (queued `SWP_HIDEWINDOW`, no activation) at Heavy, after the surface holds the picture, and shows it again on the resume; the renderer tells the controller, which silences the program for any pause.
- No `NtSuspendProcess`, `DebugActiveProcess` or `SuspendThread` exists in `crates` or `apps` (the acceptance grep prints nothing).

## Measured evidence (acceptance quotes)

- Probe in Duplicate (WallpaperVolume 100 in the scratch folder): `audio summary label=app-duplicate sessions=2 audible_sessions=1 max_audible=0.049994 per_pid=31356:0.049994,35628:0.000000`; the per-session lines read `level=1.000 audible=0.049994` for the master's program and `level=0.000 audible=0.000000` for the follower's.
- Applied levels per role at WallpaperVolume 40 (ignored test, two monitors): slot 1 `role Some("Master")`, applied levels `[0.0, 0.4]`; slot 0 `role Some("Follower")`, applied levels `[0.0]`. Both renderers logged `engine started engine="Application"`.
- Silenced (VolumeDesktop on, one renderer): applied levels `[0.0]` while the rule held (checked again 4 s later), then `[0.0, 0.4]` after VolumeDesktop went off.
- Input (renderer's own call posted to the test app): the app's log read `input mousemove x=80 y=50`, `input lbuttondown x=80 y=50`, `input lbuttonup x=80 y=50`, `input key vk=65 up=false`, `input key vk=65 up=true` (the same log also held the maintainer's real cursor moves, which the OS delivers to a visible child window).
- Heavy pause: `heavy pause engine="Application" frame=0.9996923208236694`, `application paused level=Heavy`, the program's process still alive and its window hidden; then `application resumed`, `held frame released engine="Application" after_ms=1001` and the window visible again.
- `cargo xtask ci` (fmt, clippy -D warnings, test --workspace) exit 0.

## Task Commits

1. **Task 1: The test app's sound follows the global volume and the follower is silent** - `b8c11192` (feat)
2. **Task 2: Input forwarding to Application wallpapers** - `658a2d69` (test, RED: five failing tests against stubs), `e3fdc5bb` (feat, GREEN)
3. **Task 3: Pause without suspension, FEATURES and the D-049 addition** - `b839ec0f` (docs, with the ignored Heavy-pause test)

**Plan metadata:** the docs(04-80) completion commit that holds this file.

## Files Created/Modified

- `apps/sucrose/src/render/audio.rs` - `for_application`, `application_level`, `set_paused`, the application branch of `update`, tests
- `apps/sucrose/src/render.rs` - the Application controller, the pause told to the controller
- `apps/sucrose/src/render/app.rs` - the shared target, `takes_input`, `forward_input`, `set_paused`, `set_volume`
- `crates/sucrose-platform/src/app.rs`, `os_windows/app.rs`, `unsupported.rs` - the pure input rules, `post_input`, `hide`, `show`, `is_shown` (non-Windows stubs)
- `apps/sucrose/tests/engines.rs` - four ignored desktop tests and a rules-aware service helper
- `docs/FEATURES.md`, `docs/DECISIONS.md` - the rows and the D-049 amendment (no new decision id)

## Decisions Made

- The pause behaviour for a foreign app (Light silences, Heavy also hides its window) is recorded in D-049 as written in the plan; it is reversible and still awaits the maintainer's confirmation.
- Wheel as a real `WM_MOUSEWHEEL` (the plan's wording), a deliberate difference from the legacy amount-as-lParam, recorded in FEATURES and D-049.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Non-Windows stubs for the new AppProcess calls**
- **Found during:** Task 2
- **Issue:** `AppProcess::{post_input, hide, show, is_shown}` exist only in the Windows module; macOS and Linux must keep compiling (D-002), and `unsupported.rs` is not in the plan's file list.
- **Fix:** Added four no-op stubs to `crates/sucrose-platform/src/unsupported.rs` (the file is `w/crlf`; the edit kept CRLF on all 343 lines).
- **Commit:** e3fdc5bb

**2. [Rule 2 - Missing critical] A controller pause path and a visibility probe**
- **Found during:** Tasks 1 and 3
- **Issue:** The plan has the pause silence the program through "the controller", but the engine handle has no route to it, and a hidden window needs a read-only proof.
- **Fix:** `AudioController::set_paused` (only an Application controller acts on it), called by the renderer after the engine accepted a pause; `AppProcess::is_shown` for the test.
- **Commit:** b8c11192, e3fdc5bb

### Plan-shape notes

- The Heavy hide (`AppEngine::set_paused`, `AppProcess::hide` and `show`) landed in the Task 2 commit because it sits in the same files; Task 3's commit holds its ignored test, FEATURES and DECISIONS.
- One more ignored test than the plan lists, `input_posted_to_an_application_reaches_its_window`, proves the Windows posting path against the test app's own log without synthesizing real input.
- `apps/sucrose/src/render.rs` was `w/lf` in the working tree (the plan listed it as CRLF); nothing was converted. Only `unsupported.rs` and `docs/FEATURES.md` are CRLF; both still are, and `docs/FEATURES.md` still has no final newline.

---

**Total deviations:** 2 auto-fixed (1 blocking, 1 missing critical). **Impact:** no scope growth beyond what the plan's behaviour needs.

## Issues Encountered

- A first run of `a_silenced_application_is_set_to_level_zero_and_comes_back` waited for an engine start on every monitor slot; with one assigned monitor only one renderer exists, so it now waits for the one start line. No flaky test was seen.

## Known Stubs

None.

## Threat Flags

None: input goes only to the embedded program's own windows (T-04-171) and nothing about an event is logged; the quieter-executable risk after a killed renderer is the accepted T-04-172 and is recorded in FEATURES.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 04-81 can run the real-desktop checks: A4 (mouse and keyboard over DISPLAY1 show in the test app and its log), A6 (the Heavy-paused app shows its last picture, not black), and mark WAPI-07 and PLAY-02..05 under the Round E complete rule. This plan marks nothing.
- Open for the maintainer: confirm the Light-silences and Heavy-hides pause behaviour of D-049.

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-30*

## Self-Check: PASSED
