---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 78
subsystem: engines-application
tags: [round-e, application-wallpaper, aurora, type-06, d-28, d-29, d-30, job-object, win-event]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "RendererJob (kill-on-close job), the WinEvent hook pattern, audio::descendants, the Engine/SurfacePump seam, the desktop surface, synth-library and the engine report"
provides:
  - "sucrose_platform::app: EMBED_BUILT, APP_WINDOW_TIMEOUT, ENGINE_GRACE, argument_tail, WindowCandidate, Choice, choose, embedded_style, embedded_ex_style, AppWindow, AppWindowError (pure, every OS)"
  - "Windows AppProcess::{start, wait_for_window, embed, move_to, pid}: the exe in a kill-on-close job of its own, window events plus one scan filtered by the started process tree, Play! clicked with BM_CLICK, real window handle embedded as a borderless child of the surface"
  - "AppEngine (apps/sucrose/src/render/app.rs) behind the Engine trait, log line application window embedded class= hwnd= pid="
  - "Assignment.arguments and PROTOCOL_VERSION 16; the Application gate (an .exe inside the theme folder); WallpaperType::Application in PLAYABLE; the embedder reported installed on Windows"
  - "examples/app_wallpaper.rs (the Win32 test app, modes plain, engine-class, launcher, nowindow, sound, mover, recreate) and cargo xtask synth-library --app-fixtures"
affects: [04-79, 04-80, 04-81]
plan_head_before: 0a5aed2e1d0e213050086717a52bb09e82f6371c
plan_head_after: a81117d5b129b586b81a79f279a0d0ea19b777ea
actuals:
  tokens: 19000
  tasks: 2
  commits: 3
tech-stack:
  added: []
  patterns:
    - "A foreign program's window is embedded only from the started process tree (descendants over a ToolHelp snapshot), after a SendMessageTimeoutW answer check, with queued (SWP_ASYNCWINDOWPOS) positions so a hung program never blocks the surface thread"
    - "Pure window-choice and style rules in sucrose-platform so they are tested on every CI OS; the Windows module only gathers the candidates"
key-files:
  created:
    - crates/sucrose-platform/examples/app_wallpaper.rs
    - crates/sucrose-platform/src/app.rs
    - crates/sucrose-platform/src/os_windows/app.rs
    - apps/sucrose/src/render/app.rs
  modified:
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-platform/src/os_windows/audio_session.rs
    - crates/sucrose-platform/src/unsupported.rs
    - crates/sucrose-core/src/theme.rs
    - crates/sucrose-core/tests/theme.rs
    - crates/sucrose-ipc/src/protocol.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/engines.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/portal.rs
    - xtask/src/synth_library.rs
    - docs/FEATURES.md
key-decisions:
  - "argument_tail follows the legacy Processor.Parse exactly: a quote in front unless the text starts with one, a quote at the end unless it ends with one; a missing or empty text passes no argument (the legacy passed a lone quote for an empty text, the plan keeps none)"
  - "choose takes the process tree as an argument so it ignores windows of other processes itself (T-04-167), not only the caller's filtering"
  - "A launcher whose Play! button was clicked is never embedded itself; it is dropped from the candidates"
  - "Pause and volume of an Application wallpaper answer Unsupported until 04-80, never a pretended success"
requirements-completed: []
duration: "24 min"
completed: 2026-11-30
status: complete
coverage:
  - id: D1
    description: "An Application theme (app-plain) plays on DISPLAY1: the renderer starts the exe from the theme folder, waits for its window, embeds that real window in the surface (the app reports size 1920x1080 after the embed) and logs application window embedded with class, hwnd and pid"
    requirement: TYPE-06
    verification:
      - kind: other
        ref: "cargo xtask synth-library --app-fixtures run on DISPLAY1 (target/app-tracer): Renderer log 'application window embedded class=SucroseAppFixture hwnd=0x7f09c4 pid=25264' and 'engine started engine=\"Application\"'; app log 'window class=SucroseAppFixture hwnd=0x7f09c4' then 'size w=1920 h=1080'"
        status: pass
    human_judgment: false
  - id: D2
    description: "Ending the renderer or the service ends the app: no app_wallpaper process is left after taskkill of sucrose.exe"
    requirement: TYPE-06
    verification:
      - kind: other
        ref: "tasklist.exe app_wallpaper count 1 while running, 0 and sucrose.exe 0 after taskkill.exe /IM sucrose.exe /F"
        status: pass
    human_judgment: false
  - id: D3
    description: "The theme gate accepts an Application Source only when it is an .exe inside the theme folder; Arguments travels in the assignment as one quoted argument"
    requirement: TYPE-06
    verification:
      - kind: unit
        ref: "crates/sucrose-core/tests/theme.rs#an_application_theme_refuses_a_source_that_is_not_an_exe_a_folder_a_path_outside_or_an_address"
        status: pass
      - kind: unit
        ref: "crates/sucrose-platform/src/app.rs#arguments_become_one_quoted_argument_and_nothing_stays_nothing"
        status: pass
    human_judgment: false
  - id: D4
    description: "The service reports the application embedder installed on Windows and Application is playable (the Portal card enables Use from that report)"
    requirement: TYPE-06
    verification:
      - kind: unit
        ref: "apps/sucrose/src/engines.rs#the_application_embedder_is_installed_where_it_is_built_and_application_is_offered_with_aurora"
        status: pass
    human_judgment: false
  - id: D5
    description: "The picture of the embedded window on the real desktop (no caption, border or taskbar button) was not looked at; the 04-81 checkpoint covers it"
    verification: []
    human_judgment: true
    rationale: "The unattended tracer proved the embed through the logs and the app's own size line; no capture was taken because capture.ps1 works on a process main window and the surface is a child of the shell"
---

# Phase 4 Plan 78: The Application wallpaper tracer Summary

**An Application theme's exe starts in a kill-on-close job of its own, its real top-level window is found through window events among the started process tree and embedded borderless in the desktop surface on DISPLAY1, and the program ends with its renderer; the test app, `Assignment.arguments` (protocol 16), the .exe gate and `synth-library --app-fixtures` come with it.**

## Performance

- **Duration:** 24 min
- **Started:** 2026-11-30T17:58:14.692Z
- **Completed:** 2026-11-30T18:23:00Z
- **Tasks:** 2
- **Files modified:** 18 (4 created)

## Accomplishments

- Tracer run (target/app-tracer, DISPLAY1, service started with `--no-portal`, `SUCROSE_LOG=debug`):
  - Renderer log: `application window embedded class=SucroseAppFixture hwnd=0x7f09c4 pid=25264`, then `engine started engine="Application"`; Service log: `wallpaper placed monitor=\\.\DISPLAY1 ... theme="app-plain" rect=[0, 0, 1920, 1080]`.
  - The app's own log (app-wallpaper.log): `started pid=25264 cmdline="E:\...\app-plain\app_wallpaper.exe"` (no Arguments, so none passed), `size w=620 h=317`, `window class=SucroseAppFixture hwnd=0x7f09c4`, `size w=1920 h=1080` (the window was restyled and now fills the surface).
  - tasklist.exe: app_wallpaper count 1 while running; after `taskkill.exe /IM sucrose.exe /F` app_wallpaper 0 and sucrose.exe 0.
- A DPI-unaware test app (no manifest) parented into the Per-Monitor-V2 surface without trouble on this machine; no extra DPI work was needed.
- `cargo xtask ci` passes (fmt, clippy, workspace tests); the verify command of Task 1 was run in its parts (build, tests, synth-library, service start, greps, taskkill), the 15 s sleep as a 15 s wait.

## Task Commits

1. **Task 1: The test app embeds on DISPLAY1** - `723b3a35` (feat)
2. **Task 2: The pure rules of the embed** - `390708ba` (test)
3. **Fix: the portal test for an Application Use** - `a81117d5` (fix, see Deviations)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md and ROADMAP.md.

## Files Created/Modified

See the front matter. FEATURES.md: the Application row notes the 04-78 tracer (status stays not done; 04-81 marks TYPE-06).

## Decisions Made

See key-decisions. No DECISIONS.md entry: D-28..D-30 are applied as decided.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking, plan order] The pure rules arrived in Task 1, their tests in Task 2**
- **Found during:** Task 2 (tdd)
- **Issue:** Task 1's tracer needs `argument_tail`, `choose` and the style masks, so Task 2's behaviors already existed when its tests were written: there was no RED to show (fail-fast rule 1 investigated: the feature exists because the plan's own order requires it).
- **Fix:** Task 1 committed the rules without a test module; Task 2 committed the tests (10 in `app::tests`) and they pass.
- **Committed in:** 723b3a35, 390708ba

**2. [Rule 1 - Bug] Two tests asserted an Application theme is not playable**
- **Found during:** Task 1 (`cargo test -p sucrose-core theme`, `cargo xtask ci`)
- **Issue:** `every_type_takes_the_source_its_kind_decides` (crates/sucrose-core/tests/theme.rs) gave an Application theme `video.mp4`, and the portal test `use_of_an_application_theme_is_refused_and_the_selection_is_unchanged` expected `TypeNotPlayable`; the first now needs an .exe, the second failed in CI because the type plays.
- **Fix:** the table test refuses a non-.exe file and an address for Application; the portal test (the Round E note says portal.rs is not edited; this one assertion was obsolete by design, E6) is renamed `use_of_an_application_theme_whose_source_is_not_an_exe_is_refused_and_the_selection_is_unchanged` and expects `UseRefusal::Corrupt` (the gate's SourceInvalid) with the selection unchanged.
- **Files modified:** crates/sucrose-core/tests/theme.rs, apps/sucrose/tests/portal.rs
- **Committed in:** 723b3a35, a81117d5

**3. [Rule 3 - Blocking] clippy large_enum_variant on ToRenderer**
- **Found during:** Task 2 verify (clippy -D warnings)
- **Issue:** the new field took `Assignment` past clippy's 200-byte threshold.
- **Fix:** `#[allow(clippy::large_enum_variant)]` with a reason on `ToRenderer` (one assignment per renderer; boxing would touch every site and does not change the wire form anyway).
- **Files modified:** crates/sucrose-ipc/src/protocol.rs
- **Committed in:** 723b3a35

**4. [Rule 3 - Blocking] Small signature and file differences from the plan text**
- `choose(candidates, tree, since_first)` takes the process tree (the plan's behavior list requires it to ignore other processes); `AppWindow` and `AppWindowError` live in the pure `app.rs` (so the unsupported stub shares them); `move_to(window, surface, rect)` takes the window and the surface handle because the pump owns them; the `windows` feature `Win32_System_Environment` was added (GetCommandLineW for the test app's raw command line, no new crate); `audio_session::process_parents` became `pub(super)`; `xtask` gained `generate_full_with` so tests need no built test app; tests of the gate live in crates/sucrose-core/tests/theme.rs.

**Total deviations:** 4 auto-fixed. **Impact:** none on scope.

## Issues Encountered

- Until 04-80 the renderer logs two WARN lines at every Application start (`cannot set the master's volume` and `cannot change the volume`, `The volume of an Application wallpaper is not supported by this engine`) and a pause answers Unsupported: intentional, never a pretended success.
- Not in this plan (04-79): the renderer does not yet exit when the program ends on its own after the embed, windows that fight the embed are not handled, the launcher report and the per-mode process counts on two monitors are not tested. A process the program starts in the instant before it joins the job (the spawn-to-join gap of `RendererJob::spawn`) would escape the job, as for any child; the app's tree is also in the service's job through inheritance.
- Line endings: cargo fmt rewrote CRLF files; restored CRLF before each commit on crates/sucrose-core/src/theme.rs, crates/sucrose-core/tests/theme.rs, crates/sucrose-ipc/src/protocol.rs, crates/sucrose-platform/Cargo.toml, crates/sucrose-platform/src/lib.rs, crates/sucrose-platform/src/os_windows/audio_session.rs, crates/sucrose-platform/src/unsupported.rs and apps/sucrose/tests/portal.rs. apps/sucrose/src/render.rs, engines.rs, service.rs, os_windows.rs and xtask/src/synth_library.rs are `w/lf` here (the plan expected render.rs CRLF); new files are LF. docs/FEATURES.md keeps CRLF and no final newline.

## Known Stubs

None. The Unsupported pause and volume answers are tracked above and land in 04-80.

## Threat Flags

None beyond the plan's register: T-04-166 (gate: .exe inside the folder; CreateProcess, no shell, no elevation; own job), T-04-167 (only the started process tree is considered, tested with a foreign Engine window), T-04-168 (answer check before embed, queued positions) are mitigated as planned.

## User Setup Required

None.

## Next Phase Readiness

04-79 can build on `AppProcess` and the fixtures (app-launcher, app-nowindow, app-mover, app-recreate exist already) for the per-mode process counts, the Play! report, timeouts and fighting windows; 04-80 adds input, sound and pause. TYPE-06 stays open until 04-81.

## Self-Check: PASSED

- Files exist: crates/sucrose-platform/examples/app_wallpaper.rs, crates/sucrose-platform/src/app.rs, crates/sucrose-platform/src/os_windows/app.rs, apps/sucrose/src/render/app.rs.
- Commits 723b3a35, 390708ba, a81117d5 are on develop-rust; acceptance greps: PROTOCOL_VERSION 16 (1), Application in PLAYABLE (1), app-fixtures in synth_library.rs (13).

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-30*
