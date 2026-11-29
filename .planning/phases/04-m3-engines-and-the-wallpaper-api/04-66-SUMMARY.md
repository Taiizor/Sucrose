---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 66
subsystem: performance-rules
tags: [heavy-pause, cef, webview2, trysuspend, lifecycle-freeze, held-frame, round-d, perf-01, play-05]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "the two-step Heavy pause of 04-65 (Light step, PrintWindow held frame, then Engine::set_paused(true, Heavy)), D-044, the CEF and WebView2 pumps with their in-page pause"
provides:
  - "sucrose_engine_web::pause::PauseState and Step: the order of page pause, Heavy hold and release for both web engines, and the rule that no data or volume call reaches a paused page"
  - "CefHost::freeze and thaw: the browser window is hidden and the page lifecycle frozen over the in-process DevTools protocol (Page.setWebLifecycleState), CPU throttling 20x when that is refused"
  - "Host::suspend and resume on WebView2: SetIsVisible(false) plus TrySuspend, SetIsVisible(true) plus Resume"
  - "the ignored tests a_heavy_pause_suspends_a_web_theme_on_cef and a_heavy_pause_suspends_a_web_theme_on_webview2"
affects: [04-67, 04-71]
requirements-completed: []
commits: 2
plan_head_before: 4be28507a2fab7e4ade7da61e713f2230eaeb90d
plan_head_after: aa8b8472c9ea4bc4e6b809f5e8b2996966d6aada
actuals:
  tokens: 11500
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns: ["a shared pause state machine that both web engines map to their own calls", "a page that is paused at either level gets nothing from the system and the newest values on the resume"]
key-files:
  created:
    - crates/sucrose-engine-web/src/pause.rs
  modified:
    - crates/sucrose-engine-web/src/lib.rs
    - crates/sucrose-engine-cef/src/browser.rs
    - crates/sucrose-engine-cef/src/engine.rs
    - crates/sucrose-engine-webview2/src/host.rs
    - crates/sucrose-engine-webview2/src/engine.rs
    - apps/sucrose/tests/portal.rs
    - docs/FEATURES.md
key-decisions:
  - "The pause order lives in one pure module of sucrose-engine-web (PauseState with Step::PagePause, PageResume, Hold, Release) and each engine maps the steps to its own calls, so the two engines cannot drift apart and the order is unit-tested without a browser"
  - "The held picture of both web engines comes from the existing PrintWindow capture of the desktop surface (frame 1.0 on CEF and on WebView2), so no engine-specific snapshot (CEF Page.captureScreenshot, WebView2 CapturePreview) and no DesktopSurface::hold_pixels were needed"
  - "Data and volume calls are held back while the page is paused at either level (Light too), as the plan says, and are sent once on the resume from the stored newest state"
requirements: [PERF-01, PLAY-05]
duration: 11 min
completed: 2026-11-29
status: complete
coverage:
  - id: D1
    description: "A Heavy pause of a CEF wallpaper keeps the picture, hides the browser window and freezes the page lifecycle; the resume thaws and shows it"
    requirement: PERF-01
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#a_heavy_pause_suspends_a_web_theme_on_cef"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-web/src/pause.rs#a_heavy_resume_releases_the_page_before_the_resume_script"
        status: pass
    human_judgment: true
    rationale: "The run proves the capture is lit (frame 1.0) and the freeze call was accepted; that the desktop keeps showing the picture to the eye and the page plays on in place after the resume was not looked at (no desktop capture is allowed), it is a maintainer check at 04-71"
  - id: D2
    description: "A Heavy pause of a WebView2 wallpaper keeps the picture, sets the view invisible and suspends it; the resume makes it visible and calls Resume"
    requirement: PERF-01
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#a_heavy_pause_suspends_a_web_theme_on_webview2"
        status: pass
    human_judgment: true
    rationale: "As D1: TrySuspend answered ok=true and the frame was 1.0, the picture and the playback after the resume are the maintainer's check at 04-71"
  - id: D3
    description: "While a page is paused at either level no system data, compatible call or volume call reaches it and the newest values go out on the resume"
    requirement: PLAY-05
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-web/src/pause.rs#nothing_reaches_the_page_while_paused_and_the_newest_values_follow_the_resume"
        status: pass
    human_judgment: true
    rationale: "The state machine is unit-tested; that a real page gets no data call while paused and the newest one after the resume was not read back from a page in a run"
  - id: D4
    description: "The generated Video, GIF and YouTube pages pause and resume under Heavy through the same steps"
    requirement: PLAY-05
    verification: []
    human_judgment: true
    rationale: "They share the pump and the steps, but no generated page was played under Heavy in a run (only the Web tone fixture), so this is not checked for 04-71"
  - id: D5
    description: "FEATURES states Heavy pause on CEF and WebView2"
    verification:
      - kind: other
        ref: "grep -c 'Heavy pause on CEF' docs/FEATURES.md (1), git ls-files --eol docs/FEATURES.md (w/crlf)"
        status: pass
    human_judgment: false
---

# Phase 4 Plan 66: Heavy pause for CEF and WebView2 Summary

**A Heavy pause now makes CEF hide its window and freeze the page lifecycle over the in-process DevTools protocol, and makes WebView2 set its view invisible and call TrySuspend, both behind the PrintWindow held frame of 04-65 (frame 1.0 on both), and a paused page gets no system data or volume call until the resume.**

## Performance

- **Duration:** 11 min
- **Started:** 2026-11-29T15:57:00Z
- **Completed:** 2026-11-29T16:09:00Z
- **Tasks:** 2
- **Files modified:** 8

## Accomplishments

- `sucrose-engine-web/src/pause.rs`: `PauseState` turns a pause (Light or Heavy) or a resume into the ordered steps `PagePause`, `Hold`, `Release`, `PageResume`; a Heavy pause after the Light one is only `Hold`, a Heavy resume is `Release` then `PageResume`, a pause of an already held page changes nothing. It also remembers a data or volume push that came while paused and hands it out once on the resume. Seven unit tests were observed failing against a stub first (6 of 7 red) and pass now.
- CEF: `CefHost::freeze` hides the browser window (SW_HIDE) and calls `Page.setWebLifecycleState` with `frozen` through `execute_dev_tools_method` (no port, fixed names and values, T-04-144); when the method is refused it calls `Emulation.setCPUThrottlingRate` with 20. `thaw` sets the lifecycle `active` (or the rate 1), then shows the window without activating it. The pump runs the steps in order and logs `heavy pause engine="Cef" frozen=true throttled=false` and `heavy resume engine="Cef" frozen=true`.
- WebView2: `Host::suspend` sets the controller invisible and calls `ICoreWebView2_3::TrySuspend`, its completion logs `webview suspended ok=`; `Host::resume` makes the view visible and calls `Resume`. The pump logs `heavy pause engine="WebView2" suspended=true` and `heavy resume engine="WebView2"`.
- Both pumps skip the data push, the compatible calls of a loop or shuffle change and the volume call of a generated page while the page is paused and run them once on the resume with the stored newest state.
- The Heavy pause on both engines needed no engine-specific snapshot: PrintWindow of the desktop surface caught the page (frame 1.0), so the plan's contingency (CEF Page.captureScreenshot, WebView2 CapturePreview, hold_pixels) was not built and the Light fallback never fired.

## Capture path and log lines of the two runs

Both tests played the `tone` fixture with the Heavy pause rule (Memory Pause at 1, every other rule Resume) on two monitors (DISPLAY1 and DISPLAY9), engine lines read from the renderer logs. The capture path on both engines was the surface's PrintWindow copy of 04-65.

CEF (CefSharpLive):

```
engine started engine="Cef"
sucrose::render::heavy: heavy pause engine="Cef" frame=1.0
sucrose_engine_cef::engine: heavy pause engine="Cef" frozen=true throttled=false
sucrose_engine_cef::engine: heavy resume engine="Cef" frozen=true
```

WebView2 (WebViewLive):

```
engine started engine="WebView2"
sucrose::render::heavy: heavy pause engine="WebView2" frame=1.0
sucrose_engine_webview2::engine: heavy pause engine="WebView2" suspended=true
sucrose_engine_webview2::host::imp: webview suspended ok=true
sucrose_engine_webview2::engine: heavy resume engine="WebView2"
```

## Task Commits

1. **Task 1: Heavy pause and resume of a web wallpaper on both engines** - `5a425383` (feat)
2. **Task 2: FEATURES** - `aa8b8472` (docs)

**Plan metadata:** the commit that carries this file (docs: complete plan)

## Files Created/Modified

- `crates/sucrose-engine-web/src/pause.rs` - the pause state and its steps, with its unit tests
- `crates/sucrose-engine-web/src/lib.rs` - declares the module
- `crates/sucrose-engine-cef/src/browser.rs` - `Freeze`, `CefHost::freeze` and `thaw`, the DevTools call helper, the unsupported stubs
- `crates/sucrose-engine-cef/src/engine.rs` - the pump applies the steps, holds data and volume while paused, a queue-order test
- `crates/sucrose-engine-webview2/src/host.rs` - `Host::suspend` and `resume` (TrySuspend, SetIsVisible) and stubs
- `crates/sucrose-engine-webview2/src/engine.rs` - the pump applies the steps, holds data and volume while paused, a queue-order test
- `apps/sucrose/tests/portal.rs` - the two ignored Heavy tests
- `docs/FEATURES.md` - the "Heavy pause on CEF and WebView2" sentence in the Pause / resume row

## Decisions Made

See key-decisions above. No entry of docs/DECISIONS.md was needed: D-044 already states the two steps and the Light fallback.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The shared pause state sits in a crate the plan did not list**
- **Found during:** Task 1
- **Issue:** the plan names only the two engine crates, the renderer and the platform files; the pause order and the paused-page gate are the same for both engines, and two copies would drift.
- **Fix:** one new module `crates/sucrose-engine-web/src/pause.rs` (no OS code, no unsafe, no new crate) with the unit tests the plan asks for; each engine maps its steps.
- **Files modified:** crates/sucrose-engine-web/src/pause.rs, crates/sucrose-engine-web/src/lib.rs
- **Verification:** the unit tests, both integration tests
- **Committed in:** 5a425383

### Smaller departures

- `apps/sucrose/src/render.rs`, `surface.rs` and `unsupported.rs` were not changed: the 04-65 two-step flow and PrintWindow needed nothing more for web pages.
- WebView2's `TrySuspend` is started right after `SetIsVisible(false)` in the same step, not from the pause script's completion: the in-page pause already ran at the Light step 300 ms earlier and `TrySuspend` only needs the view invisible. `webview suspended ok=true` was read in the run.
- The CEF freeze result is "the call was accepted" (`execute_dev_tools_method` returned a message id); the asynchronous DevTools answer is not read, so `frozen=true` does not prove Chromium froze the page. The throttle fallback only fires when the call is refused at once.
- The pause tests of the plan are unit tests of the pure order plus a queue-order test per engine handle; the pump's calls into a real browser are proven by the two integration runs.
- The TDD red step was a stub of `PauseState` that returns nothing (six of seven tests failed); it was committed together with the implementation, as in 04-65.

---

**Total deviations:** 1 auto-fixed (1 blocking), 5 smaller departures
**Impact on plan:** none on scope; the shared module keeps the two engines identical.

## Issues Encountered

None. `cargo xtask ci` passed (exit 0). Both ignored tests passed on the first run; no process of mine is left (tasklist shows no sucrose.exe).

## Findings flagged for /gsd-verify-work and 04-71

- Not checked: the desktop keeps showing the paused picture to the eye on CEF and WebView2 and the page plays on in place after the resume (only logs and the capture fraction; no screen capture is allowed).
- Not checked: that Chromium really froze the CEF page (the DevTools answer is not read) and that a playing tone stops while frozen; WebView2's `TrySuspend` answered `ok=true`.
- Not checked: the generated Video, GIF and YouTube pages under Heavy, a Url page, a Duplicate follower and a page that loads while Heavy-paused (the pause script is queued behind the page calls as before).
- Memory at Heavy on the web engines was not measured (04-71 measures it).

## Known Stubs

None.

## Threat Flags

None. Only fixed DevTools method names with fixed parameters go through the in-process browser host (T-04-144, mitigated); a resume always thaws or shows before the resume script (T-04-145, mitigated); no process is suspended and no debugger is attached (PLAY-05).

## Next Phase Readiness

Ready for 04-67 (the web engines' own per-page mute). 04-71 marks PERF-01 and the PLAY requirements.

## Self-Check: PASSED

Files created and modified exist, commits 5a425383 and aa8b8472 are ancestors of HEAD, `cargo xtask ci` exits 0.

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-29*
