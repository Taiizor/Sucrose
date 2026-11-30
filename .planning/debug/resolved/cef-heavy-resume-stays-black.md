---
status: resolved
trigger: "H3 (04-71): CEF'te Heavy duraklatmadan dönüşte sayfa siyah kalıyor, sonraki duraklatma \"no frame captured\" yazıyor — ayrıntılar 04-71-SUMMARY.md'de"
created: 2026-11-30T02:43:13.425Z
updated: 2026-11-30T04:45:05.357Z
---

## Current Focus
<!-- OVERWRITE on each update - reflects NOW -->

bug_class: Bohrbug (part 2, the blink: deterministic mechanism; the PrintWindow probe samples it only now and then)
part_1: stays-black fixed and committed as 518d0a9d (fix(04-66)); confirmed by the maintainer (five cycles)
part_2: the blink fixed and committed as 7ccd28b5 (fix(04-66)); confirmed by the maintainer on the release build
  2026-11-30: no black at all, the ~1 s still picture accepted, D-044 amendment approved
hypothesis: CONFIRMED H-A (part 1) and H-B1 (part 2), both fixed and confirmed on screen
test: none left
expecting: n/a
next_action: none; session resolved and archived to .planning/debug/resolved/ with its knowledge base entry
reasoning_checkpoint:
  hypothesis: "The blink is CEF's browser window covering the held frame from the thaw on: the surface paints the held
    frame itself only where no child window covers it (WS_CLIPCHILDREN), and CefHost::thaw shows the browser window and
    Chromium's widget at once, before Chromium has presented its first frame after the freeze (it dropped its surfaces at
    the freeze; the browser background is opaque black), so the window shows black until that frame"
  confirming_evidence:
    - "E1/E4/E5: the surface reads 0.0 from the thaw on while CEF's window is visible, before the release (part 1); after part 1 one black sample at +0.031..+0.053 s after the show in 3 of 6 tone runs"
    - "W3: with the held frame in a layered child above CEF's window and the page kept hidden (widget-first thaw), the surface read 1.0 for 30 s while the CEF window was visible and black underneath, and 0.0 right after the overlay went: the black is CEF's own window, and a window above it covers it"
    - "BrowserSettings background_color 0xFF000000 ('Opaque black until the page paints') in CefHost::start"
  falsification_test: "with the fix the maintainer must see no black at the resume on the release build (Voxel Heat, the
    maintainer's CEF switches); any black blink falsifies it. With the overlay off (behavioural revert) the regression
    test fails at 'the held frame is above CEF's window'"
  fix_rationale: "the fix removes the first AND-gate condition: the held frame no longer lies under CEF's window but above
    it (a layered child of the surface), from the hold until the release, so whatever CEF's window shows between the
    show and its first presented frame is never on screen; the release keeps H1's rule (at least 1 s, then the engine's
    own signal: Chromium's second animation frame after the resume), and a page that never paints keeps the held frame
    for 30 s with a warning instead of showing black"
  blind_spots: "the screen itself cannot be captured (desktop safety), and the PrintWindow probe no longer catches the
    blink even without the fix (0 of 24 surface-resumes), so only the maintainer's eye shows the on-screen result;
    composition of a layered child above Chromium's output is proven at the PrintWindow level (W3), not on screen; the
    first second after a resume is now a still picture (a visible change: the page moves ~1 s later than before); a page
    that replaces requestAnimationFrame with something that never calls back keeps the held frame 30 s; the overlay
    creation at the hold was not looked at frame by frame (UpdateLayeredWindow sets the picture before the window is
    shown); multi-monitor resizing during a hold (set_rect -> update_above) not exercised"
  candidate_causes:
    - "code: the held frame is painted under the engine windows (parent paint, WS_CLIPCHILDREN), and the thaw shows CEF's window before Chromium's first frame (CONFIRMED)"
    - "environment: Chromium presents the first frame after a visibility change some frames late, with an opaque black background until then (contributing, outside our code)"
    - "code: a pixel check of the engine window as the release signal (v1) - ELIMINATED as a signal, the capture of a child window includes the windows above it (W3)"
  and_gate: "yes - the blink needs CEF's window to cover the held frame AND Chromium's first frame to lag the show;
    the fix removes the first condition for good and waits out the second (1 s floor + frames answer)"

## Symptoms
<!-- Written during gathering, then immutable -->

expected: when a Heavy pause on a CEF web wallpaper lifts (the maintainer switches back to the desktop), the page's picture comes back (the held frame until CEF paints again, then the live page); the next Heavy pause captures a non-black frame
actual: after the first Heavy resume a black screen appears and stays; the picture does not load again. The next Heavy pause logs "heavy pause keeps the picture: no frame captured engine=\"Cef\" frame=0.0"
errors: none (no ERROR line for this step; CefRenderer-0.log holds only the OAuth "Desktop Identity Consistency" warning). Renderer log target/round-d-logs/Renderer-0.2026-11-29.log: 19:14:29.258 "page loaded url=\"https://sucrose.wallpaper.engine/VoxelHeat.html\" status=200"; 19:14:40.200 "pause changed paused=true level=Heavy"; 19:14:40.534 "sucrose::render::heavy: heavy pause engine=\"Cef\" frame=1.0"; 19:14:40.538 "sucrose_engine_cef::engine: heavy pause engine=\"Cef\" frozen=true throttled=false"; 19:14:47.194 "pause changed paused=false level=Heavy"; 19:14:47.196 "sucrose_engine_cef::engine: heavy resume engine=\"Cef\" frozen=true"; 19:15:02.201 "pause changed paused=true level=Heavy"; 19:15:02.543 "sucrose::render::heavy: heavy pause keeps the picture: no frame captured engine=\"Cef\" frame=0.0"; 19:15:32.203 "pause changed paused=false level=Heavy"; 19:15:42 the service closed the renderer (engine change to WebView2). No page load or engine line between the first resume and the second pause
timeline: first seen in the 04-71 Round D maintainer checkpoint (2026-11-29, release 2be13437, step H3). The CEF Heavy pause (DevTools freeze) arrived in 04-65/04-66; the CEF Heavy resume had not been checked by eye before. H2 (built-in GIF) and H4 (WebView2, suspend) showed no black on resume. Since then db946390 (debug mpv-heavy-resume-black-gap) changed apps/sucrose/src/render/heavy.rs so the held frame waits for the engine's first frame when the engine has a clock; engines without a clock (CEF) keep the 1 s release
reproduction: CEF web wallpaper Voxel Heat (VoxelHeat.html, Web engine CefSharpLive), Pause Rule Heavy (PausePerformanceType Heavy) with the Focus rule set to Pause; focus a window so the pause triggers, then switch back to the desktop so it lifts; then pause once more and read the "heavy pause" line. The maintainer's verbatim H3 reply (04-71-SUMMARY.md): "h3 voxel heat cef: paused sonrası siyah ekran gözüktü ve orada kaldı, görüntü yüklenmedi"

## Eliminated
<!-- APPEND only - prevents re-investigating -->

- hypothesis: H-A2, our ShowWindow(SW_HIDE) of the CEF browser window hides the WebContents and SW_SHOWNOACTIVATE does
    not undo it
  evidence: E2b (hide/show only, no DevTools call): visibilityState "visible", rAF 145-146/s after the resume and the
    second capture frame=1.0 on both slots; E2a (DevTools only, no hide/show) stays hidden with rAF 0
  timestamp: 2026-11-30T02:56:29.693Z

- hypothesis: H-C, the black is specific to the VoxelHeat theme (its own pause handling or WebGL)
  evidence: E1 reproduces it with the tone fixture (plain HTML, no WebGL) on both slots
  timestamp: 2026-11-30T02:56:29.693Z

- hypothesis: v1 release signal, "a PrintWindow capture of the engine's visible child window (lit >= 0.01) tells when
    CEF has painted under the held frame"
  evidence: W3 (page kept hidden, overlay up, release disabled): the CefBrowserWindow capture read 1.0 for 30 s while the
    window was black, then 0.0 the moment the overlay went; C/W1/W2 released at the first check with the page hidden.
    A child-window capture holds the composed picture of its rectangle, siblings above it included
  timestamp: 2026-11-30T04:31:17.446Z

## Evidence
<!-- APPEND only - facts discovered -->

- timestamp: 2026-11-30T02:48:12.900Z
  checked: knowledge base (.planning/debug/knowledge-base.md) and the sibling session resolved/mpv-heavy-resume-black-gap.md
  found: no CEF Heavy resume entry. mpv-heavy-resume-black-gap (db946390) made heavy.rs wait for the first frame only for
    engines with a clock; its temporary sibling run on the tone fixture logged for CEF "heavy pause frame=1.0", "heavy
    resume frozen=true", "held frame released after_ms=992" on both slots, but nothing looked at the picture after the
    release. web-loading-white-border (6c6d9a3c): the CEF browser window is created hidden and shown with
    SW_SHOWNOACTIVATE after WS_THICKFRAME is taken off Chrome_WidgetWin_1
  implication: the known patterns do not cover this; the shared Heavy path ends with the release after ~1 s for CEF, so
    whatever is black after it is CEF's own window content

- timestamp: 2026-11-30T02:48:12.900Z
  checked: target/round-d-logs/Renderer-0.2026-11-29.log 19:14:29-19:15:42 (VoxelHeat on CEF, slot 0, one monitor)
  found: page loaded 19:14:29.258; pause Heavy 19:14:40.200 -> capture frame=1.0 at .534 -> "heavy pause engine=Cef
    frozen=true throttled=false" at .538; resume 19:14:47.194 -> "heavy resume frozen=true" at .196 (thaw ran, the
    lifecycle method was the one used); second pause 19:15:02.201 -> "no frame captured frame=0.0" at .543 (the renderer's
    own PrintWindow of the surface with the CEF child is entirely black 15 s after the resume); no CEF error, no page
    load, no engine line in between. (2be13437 had no "held frame released" line yet)
  implication: the CEF window itself shows black after the resume, for at least 15 s; the release of the held frame only
    uncovers it. Not a timing gap like mpv's

- timestamp: 2026-11-30T02:48:12.900Z
  checked: crates/sucrose-engine-cef/src/browser.rs CefHost::freeze / thaw, engine.rs apply_pause,
    crates/sucrose-engine-web/src/pause.rs (step order)
  found: freeze = ShowWindow(host window, SW_HIDE) + DevTools Page.setWebLifecycleState {state: "frozen"} (fallback
    Emulation.setCPUThrottlingRate 20). thaw = Page.setWebLifecycleState {state: "active"} + ShowWindow(SW_SHOWNOACTIVATE);
    the answers of the DevTools calls are not read. Resume order: Release (thaw) then PageResume (page's pause call false).
    CEF 156.0.31: CefBrowserHost::WasHidden is documented "only used when window rendering is disabled"
  implication: nothing on the resume path tells Chromium that the WebContents is visible again if the freeze made it
    hidden; Chromium's SetWebLifecycleState frozen is known (page_handler.cc, "TODO: instead of forcing a visibility
    change...") to call WebContents::WasHidden() and active not to call WasShown() - to be confirmed by observation (E1)

- timestamp: 2026-11-30T02:48:12.900Z
  checked: apps/sucrose/tests/portal.rs a_heavy_pause_suspends_a_web_theme (the 04-66 CEF Heavy test)
  found: it stops right after the "heavy resume" line; no check of the page or the picture after the resume
  implication: why not caught: no gate looked at a CEF page after a Heavy resume

- timestamp: 2026-11-30T02:52:48.854Z
  checked: E1 run of the temporary ignored test tmp_cef_heavy_resume_probe (apps/sucrose/tests/portal.rs, debug build,
    tone fixture on CEF, two slots DISPLAY1 + DISPLAY9, developer port 9370/9371, Memory rule -> Pause -> Resume -> Pause
    through PerformanceAction; probe target/heavy-gap-probe/probe.ps1 on our own SucroseDesktopSurface windows;
    logs target/cef-heavy-probe/e1-test.log, probe target/cef-heavy-probe/e1.csv)
  found: REPRODUCED on both slots with the tone fixture (not theme-specific). Page state over CDP Runtime.evaluate:
    before the pause visibilityState "visible", hidden false, 145 requestAnimationFrame callbacks in 1 s; 3 s and ~10 s
    after "held frame released" visibilityState "hidden", hidden true, 0 rAF callbacks. Second pause: "heavy pause keeps the
    picture: no frame captured frame=0.0" on both slots (first pause frame=1.0). Window tree: before the pause
    CefBrowserWindow:v | Chrome_WidgetWin_1:v | Chrome_RenderWidgetHostHWND:v | Intermediate D3D Window:v, lit 1.0; at the
    freeze all hidden and Chrome_RenderWidgetHostHWND gone; at the thaw (+0.05 s after "heavy resume") all visible again,
    still no Chrome_RenderWidgetHostHWND, and the surface's PrintWindow lit fraction 0.0 from then on, already while the
    frame was still held (the visible CEF window covers the held frame; held frame released after_ms=989)
  implication: the black is CEF's own visible window whose WebContents stays hidden after the resume (Blink sees the
    page hidden, no frames are produced). It starts at the thaw, not at the release, so no hold length can fix it.
    Supports H-A; still to tell apart whether the hiding comes from the DevTools freeze or from our SW_HIDE of the browser
    window

- timestamp: 2026-11-30T02:56:29.693Z
  checked: E2a (SUCROSE_TMP_NOHIDE: DevTools freeze/active only, the browser window never hidden or shown; logs
    target/cef-heavy-probe/e2a-nohide-test.log, e2a-nohide-logs) and E2b (SUCROSE_TMP_NOFREEZE: SW_HIDE / SW_SHOWNOACTIVATE
    only, no DevTools call; e2b-nofreeze-*), same test, tone fixture, two slots
  found: E2a: during the pause the page answers nothing (frozen, CDP evaluate times out -> null); after the resume
    visibilityState "hidden", rAF 0 at +3 s and +10 s on both slots; second capture "no frame captured frame=0.0" on both.
    E2b: during the pause visibilityState "hidden" but rAF still 145-146/s (the page keeps running); after the resume
    "visible", rAF 145-146; second capture frame=1.0 on both slots
  implication: the DevTools lifecycle pair alone leaves the page hidden after "active" (H-A confirmed as the cause); the
    window hide/show alone is symmetric, so H-A2 is eliminated. In E1 the window show after "active" did not undo the
    hidden state the freeze set. The window hide alone does not stop the page (rAF 146/s), so the lifecycle freeze is the
    part of the Heavy step that saves CPU and has to stay

- timestamp: 2026-11-30T03:00:47.128Z
  checked: E3 with the full freeze (browser window hidden + DevTools frozen), one thaw addition at a time
    (SUCROSE_TMP_THAW; logs target/cef-heavy-probe/e3a-washidden-*, e3b-resize-*, e3c-widget-*; the renderer logs confirm
    "tmp thaw variant tmp_thaw=<variant>" on both slots)
  found: e3a washidden (CefBrowserHost::WasHidden(false) after "active"): still "hidden", rAF 0, second capture 0.0 on
    both slots (no crash; CEF 156 documents WasHidden for windowless browsers only). e3b resize (browser window to 0x0
    and back to its client size): "visible", rAF 138-146 at +3 s and +10 s, second capture frame=1.0 on both slots.
    e3c widget (SW_HIDE then SW_SHOWNOACTIVATE of Chromium's Chrome_WidgetWin_1 after the browser window is shown):
    "visible", rAF 144-146, second capture frame=1.0 on both slots
  implication: a visibility change of Chromium's own widget window (the aura root) after "active" makes the page visible
    again; showing the outer CEF browser window does not, after the DevTools freeze has hidden the page. The resize route
    also works but hands the page two resize events (0x0 and back) on every resume, which a theme sees; the widget route
    only changes visibility, which is what the page should see on a resume

- timestamp: 2026-11-30T03:09:25.818Z
  checked: fix applied in crates/sucrose-engine-cef/src/browser.rs (set_shown hides Chromium's widget Chrome_WidgetWin_1
    first and the browser window second in CefHost::freeze; CefHost::thaw shows the browser window, then the widget,
    after "active"; chromium_widget helper shared with show_browser_window; unit tests pass); runs E4 (tone, probe.ps1),
    E5 (tone, faster probe target/cef-heavy-probe/probe2.ps1, ~60 ms per surface), E6 (the maintainer's Voxel Heat theme
    copied from target/round-d-lib into the test's scratch library, page loaded VoxelHeat.html on both slots), E7 (the same
    test on WebView2, tone, for comparison); logs target/cef-heavy-probe/e4-*..e7-*
  found: E4, E5, E6 on both slots: visibilityState "visible" with rAF 136-146 (tone) / 56-70 (Voxel Heat) at +3 s and
    +10 s after the release; second Heavy pause captures frame=1.0 / 0.99999 (no "no frame captured"); the window tree
    after the thaw has Chrome_RenderWidgetHostHWND again. Surface lit fraction from the thaw on: 1.0 except ONE sample
    of 0.0 at +0.031..+0.053 s after "heavy resume" on 3 of 6 surface-runs with tone (E4 both slots, E5 slot 1; the next
    sample, +0.10..+0.16 s, is 1.0); Voxel Heat (E6) 0 black samples on both slots; WebView2 (E7) 0 black samples on both
  implication: the fix removes the lasting black on both fixtures, both slots. Residual: the CEF window can read black
    for up to ~0.1 s right after the thaw (Chromium's first new frame after it is shown again); WebView2 shows none

- timestamp: 2026-11-30T03:13:25.007Z
  checked: E8 x3 (tone, faster probe): the thaw shows the widget FIRST, inside the still-hidden browser window, then the
    browser window (logs target/cef-heavy-probe/e8-widgetfirst-1..3-*)
  found: 3/3 runs, both slots: visibilityState "hidden", rAF 0 after the resume, the surface reads 0.0 from +0.03 s for
    the whole 1.5 s window, second capture "no frame captured frame=0.0" - the original bug
  implication: Chromium follows the widget's effective visibility when the widget itself is shown: a widget shown inside
    a hidden browser window does not count. The order is part of the fix (hide: widget, then browser window; show:
    browser window, then widget), and a deferred show of the browser window cannot hide the short blink after the thaw.
    The order is pinned by a unit test (show_order)

- timestamp: 2026-11-30T03:24:22.036Z
  checked: regression oracle and guardrail. apps/sucrose/tests/portal.rs a_heavy_pause_suspends_a_web_theme (shared by
    _on_cef and _on_webview2): the Memory rule is now turned to Pause by PerformanceAction once every page has loaded
    (+2 s) instead of pausing from the start, and after the resume and "held frame released" on every slot the test pauses
    a second time and needs a captured picture (frame >= 0.01, no "no frame captured") on every slot. Logs
    target/cef-heavy-probe/regr-*.log, mutant-*.log, adj-*.log, workspace-test.log, clippy.log, release-build.log
  found: the first red attempt (regr-red.log, old flow, fix reverted) failed EARLIER than intended: the rule paused at
    +5 s, before the CEF page loaded at +6.4 s on a new scratch profile, so the first capture read 0.0 (a pre-existing race
    of the old test flow, not this bug; hence the flow change). With the new flow: fix reverted -> FAILED "slot 0: ... no
    frame captured engine=Cef frame=0.0" (regr-red2); fix reapplied -> 3/3 passed, second capture frame=1.0 on both slots.
    Manual mutants: M1 show order swapped (widget first) -> unit test chromiums_widget_changes_only_inside_a_visible_
    browser_window FAILS (E8 showed the desktop effect, 3/3 black); M2 freeze hides only the browser window -> unit tests
    pass, desktop test FAILS (no frame captured 0.0). Adjacent: a_heavy_pause_suspends_a_web_theme_on_webview2 2/2 passed
    (second capture 1.0 on both slots), a_heavy_pause_keeps_the_picture_and_releases_mpv passed,
    a_heavy_resume_on_mpv_keeps_the_held_frame_until_the_first_frame passed with the H1 clip (first frame 3.48/3.34 s,
    released 3.50/3.38 s, gap 0). cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings and
    cargo test --workspace (59 result lines, 0 failed) pass; cargo build --release --workspace done. CRLF restored on
    browser.rs and portal.rs after cargo fmt turned them to LF
  implication: the test tells the fix from the bug on the desktop; the fix site is covered by unit tests for the order
    and the hide/show of both windows, and by the desktop test for the call sites. Engines RUN: CEF (tone, Voxel Heat),
    WebView2 (tone), mpv (tone video, H1 clip). Built-in GIF only by its unit tests (no shared code changed)

- timestamp: 2026-11-30T03:36:21.418Z
  checked: maintainer eye check (human-verify) on the release build target/release/sucrose.exe (built 2026-11-30 03:23Z
    from the working tree with the fix), scratch data target/round-d, --no-portal, Voxel Heat on CEF (CefSharpLive),
    PausePerformanceType Heavy, FocusPerformance Pause, one monitor DISPLAY1 (DISPLAY9 VDD connected, PerDisplay with one
    assignment); Renderer log target/round-d/Log/Renderer-0.2026-11-30.log 03:31:37Z-03:33:36Z
  found: verdict "Geri geliyor, kisa siyah" (the picture comes back, but a short black blink is visible at the moment of
    the resume). Log: engine started engine=Cef 03:31:37.984, page loaded VoxelHeat.html 03:31:39.332; five full cycles,
    each "pause changed paused=true level=Heavy" -> "heavy pause engine=Cef frame=1.0" -> "frozen=true throttled=false" ->
    "pause changed paused=false" -> "heavy resume engine=Cef frozen=true" -> "held frame released engine=Cef after_ms="
    1015, 990, 1002, 1003, 998; a sixth pause at 03:33:36 frame=1.0. No "no frame captured", no "no Chromium widget"
    warning, no ERROR/WARN/panic in the Renderer and Service logs
  implication: the original defect (black that stays, next capture 0.0) is fixed on the release build by eye and by log.
    The residual blink (blind spot) is visible on Voxel Heat too, so E6's "0 black samples on Voxel Heat" was the probe
    missing it (one sample every ~60 ms over a ~0.1 s gap), not its absence. Orchestrator decision: commit this fix now,
    keep the session open, then fix the blink

- timestamp: 2026-11-30T03:42:32.433Z
  checked: part 1 committed (518d0a9d fix(04-66): a CEF Heavy resume shows the page again instead of staying black:
    browser.rs, portal.rs, FEATURES.md; CRLF kept on all three; FEATURES Pause / resume row now says the maintainer saw
    the blink on Voxel Heat on the release build). Code read for the blink: crates/sucrose-platform/src/os_windows/
    surface.rs (the held frame is painted by surface_proc in WM_ERASEBKGND / WM_PAINT of the surface itself, which has
    WS_CLIPCHILDREN, "wherever no child window covers it"), apps/sucrose/src/render/heavy.rs (release after 1 s, or for an
    engine with a clock at its first frame), apps/sucrose/src/render.rs (CEF's pump runs on the surface thread; a wake
    runs the heavy step before the pump, but the IPC thread queues the CEF resume before it asks for Resumed, so the thaw
    can run before the heavy step sees the resume)
  found: nothing keeps the held frame visible over CEF's window once the thaw shows it; the 1 s hold does not matter for
    CEF because its window covers the frame from the thaw on. Any fix that acts only at the resume would race the thaw
    (it can run on an earlier wake than Request::Resumed)
  implication: the held frame has to be above the engine's windows before the thaw, i.e. from the hold on, and go when
    the engine's windows show a picture (a real signal, like H1's first frame)

- timestamp: 2026-11-30T04:00:06.302Z
  checked: candidate fix v1 (uncommitted): a layered child of the surface (class SucroseHeldFrame, UpdateLayeredWindow,
    WS_EX_TRANSPARENT) shows the held frame above the engine windows from the hold on for an engine whose
    Engine::held_frame_above is true (CEF); the release polls every 50 ms from the resume and goes once a visible engine
    child of the surface captures lit (PrintWindow, >= 0.01). Temporary switches SUCROSE_TMP_NO_ABOVE (old behaviour),
    SUCROSE_TMP_WIDGET_FIRST (E8's thaw, the page stays hidden and black), SUCROSE_TMP_BLACK_BELOW,
    SUCROSE_TMP_NEVER_RELEASE. Temporary multi-cycle test tmp_cef_heavy_blink_probe (portal.rs, tone or Voxel Heat,
    4 cycles, CDP visibilityState + rAF per slot after each release) with probes target/cef-heavy-probe/probe3.ps1 /
    probe4.ps1 (PrintWindow of our SucroseDesktopSurface windows and of their CefBrowserWindow child). Runs: blink-a-tone-
    noabove, blink-b-tone-above, blink-c-tone-above-widgetfirst, blink-w1/w2/w3-* (csv + test logs)
  found: A (no overlay, 4 cycles x 2 slots): 1 black surface sample (+0.10 s) in 8 resumes; the probe's cadence is
    65-95 ms per surface, so a gap of a few frames is caught only sometimes. B (overlay): 0 black samples, release
    after_ms 55-74, page visible with rAF 140-146 under the overlay (Chromium renders under it). BUT C/W1/W2 (widget-
    first, the page stays hidden): the release still came at the first check (after_ms 47-71) and the surface was black
    from then on. W3 (widget-first + never release): for the whole 30 s the PrintWindow capture of the CefBrowserWindow
    child read 1.0 while the page was hidden (rAF 0) and the same child read 0.0 right after the 30 s timeout released the
    frame ("the engine shows no picture after the resume, the held frame goes anyway", after_ms 30102/30116); the surface
    read 1.0 the whole 30 s with the CEF window visible and black under the overlay
  implication: (1) PrintWindow of a child window returns the composed picture in its rectangle, siblings above it
    included, so a pixel check of the engine's window cannot see under the overlay: v1's release condition is always true
    and B's clean result was sampling luck, not the fix (H-B2, confirmed). (2) The overlay itself does what it should: it
    is composed above a visible CEF window (surface 1.0 over a black CEF window for 30 s) and Chromium keeps rendering
    under it. (3) The release needs a signal from Chromium that a new frame was produced after the thaw; the timeout path
    works

- timestamp: 2026-11-30T04:13:30.040Z
  checked: candidate v2: the release check of an engine with the frame above asks the engine (Engine::shows_resumed_picture);
    CefHost clears a Repainted mark at the freeze and, right after the thaw's show, sends the in-process DevTools method
    Runtime.evaluate of a fixed promise that settles in the page's second requestAnimationFrame (awaitPromise); a
    DevTools message observer (FramesObserver) sets the mark when that message id answers (0 = refused -> shown at once).
    Runs with the surface-only probe probe4.ps1 (34 ms cadence, 28 ms with 3 threads): blink-a2-tone-noabove (no overlay),
    blink-d1-tone-signal (overlay, release from 50 ms on at the answer), blink-d4-tone-early (mutant: release at the first
    check), blink-a3-tone-noabove-fast
  found: the frames answer arrives within 50 ms of the show: d1 released 44-67 ms after the thaw, the same as the early
    mutant d4 (51-62 ms). The probe saw 0 black surface samples in A2 (0/12), A3 (0/12), D1 (0/12) and D4 (0/12): without
    the overlay it no longer catches the blink at all (E4/E5 caught one sample at +0.031..+0.053 s in 3 of 6, run A one
    in 8), so it cannot tell a fix from the bug at this time scale; the on-screen blink the maintainer saw is not reliably
    visible to PrintWindow. Under the overlay the page stays visible with rAF 142-146 in every cycle
  implication: two animation frames say Chromium produces frames again, not that the first one is on screen (black was
    caught as late as +0.053 s after the show in E5, while d1 released from +0.044 s). The release rule becomes H1's: the
    held frame stays at least RELEASE_DELAY_MS (1 s) after the resume and then until the engine's own signal (CEF: the
    frames answer; mpv: its first frame), at most 30 s; with the held frame above CEF's window that second covers the
    show-to-first-frame gap about 8 times over. The screen itself cannot be measured here (no screen capture), so the
    maintainer's eye check on the release build decides

- timestamp: 2026-11-30T04:31:10.168Z
  checked: final part-2 fix (all temporary switches and the temporary test removed): runs blink-d1b-tone-signal-floor,
    blink-d1c-tone-signal-floor, blink-d2-voxel-signal-floor, blink-d3-tone-widgetfirst-signal (temporary, before the
    removal); then a_heavy_pause_suspends_a_web_theme_on_cef with the new assertions (b-regr-green-1..3), with the
    overlay switched off (b-regr-red-noabove), with the maintainer's 35 CEF switches from target/round-d (Engine.
    WebArguments, incl. --disable-gpu-compositing; b-regr-green-maintainer-args); adjacent: _on_webview2 (b-adj-webview2),
    a_heavy_pause_keeps_the_picture_and_releases_mpv (b-adj-mpv-heavy), a_heavy_resume_on_mpv_keeps_the_held_frame_until_
    the_first_frame with the H1 clip (b-adj-mpv-h1), built-in GIF two Heavy cycles on the desktop (blink-gif-heavy, the
    temporary test with the gif-anim theme), mutant M4 (release ignores the frames answer) on the heavy unit tests
    (b-mutant-m4); cargo fmt --check, cargo clippy --workspace --all-targets -D warnings (b-clippy), cargo test
    --workspace (b-workspace-test), cargo build --release --workspace (b-release-build, 04:28Z)
  found: per cycle and slot: "held frame above the engine" at the hold, before the freeze line; "the page produces frames
    again after the resume" 0.008-0.013 s after "heavy resume"; "held frame released" at 0.990-1.022 s; page visible with
    rAF 142-146 (tone) / 56-63 (Voxel Heat) after the release; the second Heavy pause captured frame 1.0. d3 (page kept
    hidden): no frames answer, the held frame stayed 30 s and the renderer warned "the engine shows no picture after the
    resume" (after_ms 30010/30013). Regression test green 3/3 and with the maintainer's switches; red with the overlay off
    ("the held frame is above CEF's window before the window is hidden"); M4 killed by an_engine_with_the_frame_above_
    shows_its_picture_once_it_says_so. WebView2: no "held frame above" line, passed; mpv: both tests passed (H1 clip:
    first frame 3.500/3.372 s, released 3.521/3.396 s, gap 0); GIF: no "held frame above", released after_ms 996-1000.
    fmt, clippy and the workspace tests pass; probe: 0 black surface samples in d1b, d2 (but see the probe's blindness)
  implication: the fix does what it should at every point the tools can see; engines RUN on the desktop: CEF (tone, Voxel
    Heat, the maintainer's switches), WebView2 (tone), mpv (tone video, H1 clip), built-in GIF (gif-anim). The on-screen
    result needs the maintainer's eye

- timestamp: 2026-11-30T04:41:40.809Z
  checked: maintainer eye check by the orchestrator: release build target/release/sucrose.exe (2026-11-30 04:28:14Z, the
    working tree over 518d0a9d), scratch data target/round-d, --no-portal, Library.Selected and
    Engine.DisplayAssignments[0].Theme "Voxel Heat-1", Engine.Web CefSharpLive, PausePerformanceType Heavy,
    FocusPerformance Pause, DISPLAY1 only; logs target/round-d/Log/Renderer-0.2026-11-30.log and Service.2026-11-30.log
    04:33:15Z-04:34:24Z
  found: Q1 (black blink at the resume?) "Hiç siyah yok" (no black at all); Q2 (the picture stays still about 1 s after
    each return, acceptable?) "Kabul" (accepted); Q3 (D-044 amendment as written?) "Onaylıyorum" (approved). Log: engine
    started 04:33:15.012, page loaded VoxelHeat.html 04:33:16.385. Cycle 1: rule active Focus 04:33:19.065, held frame
    above 19.407, heavy pause frame=1.0 22.347, frozen=true throttled=false 22.355, rule recovered 58.087, heavy resume
    frozen=true 58.091, the page produces frames again 58.142, held frame released after_ms=997 59.087. Cycle 2: rule
    active 04:34:06.078, held frame above 06.430, heavy pause frame=1.0 06.431, frozen 06.435, rule recovered 15.077,
    heavy resume 15.081, frames again 15.097, released after_ms=1007 16.086. Third pause 04:34:24.085: held frame above
    24.426, heavy pause frame=1.0 24.427, frozen 24.431 (stopped by the orchestrator before a resume). Two full resume
    cycles (the maintainer answered after two returns; the plan asked for 3-5). None of "the held frame stays below the
    engine's windows", "the engine shows no picture after the resume", "CEF refused the DevTools observer", "no frame
    captured", "widget"; no WARN, ERROR or panic in either log. App stopped, Sucrose.json restored byte for byte
  implication: part 2 is confirmed on screen, where the tools here cannot look: no black at the resume with the held
    frame above CEF's window; the release came 0.997 / 1.007 s after the resume, after the frames answer (0.051 / 0.016
    s); every later Heavy pause captured frame 1.0. The ~1 s still picture is accepted as the cost of the fix

- timestamp: 2026-11-30T04:41:40.809Z
  checked: (code reading only, no run, by the orchestrator's instruction) the first pause's 2.940 s between "held frame
    above the engine" (04:33:19.407450) and "heavy pause engine=Cef frame=1.0" (04:33:22.347894), against 0.99 ms and
    0.89 ms on the maintainer's later pauses; apps/sucrose/src/render/heavy.rs Step::on_timer, release_engine,
    Heavy::set_paused; crates/sucrose-engine-cef/src/engine.rs CefEngine::set_paused / queue, CefPump::apply_pause;
    crates/sucrose-engine-web/src/page.rs PageState::set_paused; crates/sucrose-platform/src/os_windows/event_loop.rs
    LoopProxy::wake; crates/sucrose-engine-cef/src/browser.rs CefHost::freeze / observe_frames; crates/sucrose-log;
    the hold-to-pause gaps in this session's desktop runs (blink-d1b/d1c/d2/d3 test logs)
  found: nothing on that path waits. on_timer logs "held frame above" after raise_held_frame has returned and then calls
    release_engine, which only spawns the "heavy-pause" thread. That thread takes Heavy::gate (held only inside
    Heavy::set_paused, which had returned before "pause changed" at 04:33:19.066), calls CefEngine::set_paused (an atomic
    store in PageState, a try_send of Command::Pause on the bounded channel and PostMessageW to the loop window: no lock,
    no wait, no CEF call) and logs "heavy pause frame=1.0". The release build logs only through
    tracing_appender::non_blocking (lossy; the stderr layer exists only in debug builds), so a log write cannot stall
    it either. The first-freeze DevTools observer registration (CefHost::observe_frames, called at the top of
    CefHost::freeze) runs on the surface thread only once the queued Pause command is pumped, that is after the "heavy
    pause frame=1.0" line: it lies inside the 7.6 ms to "heavy pause frozen=true" (04:33:22.355; 4.6 ms and 3.8 ms on the
    later pauses), so it costs a few ms at most. In this session's debug-build desktop runs the same gap was 0.8-10.3 ms
    in all 24 pauses, 1.0-1.7 ms on the 8 first pauses (two slots each of d1b, d1c, d2 Voxel Heat, d3)
  implication: the 2.9 s is not expected by the code and is not the observer registration or any CEF call: it lies
    outside our code, in the OS starting or scheduling the new short-lived thread (a new thread runs every loaded DLL's
    thread-attach under the process loader lock, which a CEF browser process a few seconds after its first page load
    can be holding, or the thread got no CPU at that moment); the logs cannot tell these apart, as no line lies in
    between. Effect: on that first pause the CEF freeze (the CPU saving) started 2.9 s late; the picture was already held
    above CEF's window from 04:33:19.407, so nothing visible changed, and a resume in that time would have dropped the
    late step through the gate's epoch check. Not a failure of the maintainer's check; noted, not fixed

## Resolution
<!-- OVERWRITE as understanding evolves -->

root_cause: |
  part 1 (fixed, 518d0a9d): crates/sucrose-engine-cef/src/browser.rs CefHost::freeze froze the page with DevTools
  Page.setWebLifecycleState "frozen", which also hides the page in Chromium, and CefHost::thaw undid it with "active",
  which only unfreezes; showing the outer CEF browser window did not make Chromium show the page again (it follows its
  own widget window, Chrome_WidgetWin_1). AND-gate: the DevTools freeze hiding the page AND no widget show on the resume.
  part 2 (the blink): the held frame lay under CEF's window. The surface paints it in its own WM_ERASEBKGND / WM_PAINT,
  only where no child covers it, and the thaw shows CEF's browser window at once; until Chromium presents its first frame
  after the freeze that window shows its opaque black background over the held frame. AND-gate: CEF's window covering
  the held frame AND Chromium's first frame lagging the show
fix: |
  part 1: 518d0a9d (set_shown hides and shows Chromium's widget with the browser window, in show_order).
  part 2: 7ccd28b5. crates/sucrose-platform/src/os_windows/surface.rs DesktopSurface::raise_held_frame: a layered
  child window of the surface (class SucroseHeldFrame, WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE, picture set
  with UpdateLayeredWindow from a 32-bit DIB, ULW_OPAQUE, put on top with SWP_NOACTIVATE) shows the held frame above the
  engine's windows; it goes with release_frame, a new hold_frame and the surface; set_rect resizes it.
  crates/sucrose-engine/src/engine.rs: Engine::held_frame_above (default false) and Engine::shows_resumed_picture (default
  true). apps/sucrose/src/render/heavy.rs: for an engine with held_frame_above the held frame is raised right after the
  capture (before the engine lets go; "held frame above the engine"), and the release keeps H1's rule: at least
  RELEASE_DELAY_MS, then until shows_resumed_picture, at most 30 s. crates/sucrose-engine-cef/src/browser.rs: Repainted
  (cleared at the freeze; after the thaw's show CefHost sends Runtime.evaluate of TWO_FRAMES, a fixed promise that settles
  in the page's second animation frame, and a DevTools message observer, FramesObserver, registered at the first freeze,
  marks it when that message id answers; a refused call marks it at once); the registration is dropped before the browser
  closes. crates/sucrose-engine-cef/src/engine.rs: CefEngine answers held_frame_above true and shows_resumed_picture from
  Repainted. apps/sucrose/tests/portal.rs a_heavy_pause_suspends_a_web_theme: on CEF the held frame is above the window
  before the freeze, the frames line comes after the resume and the release no earlier than 0.9 s after the resume and
  after the frames line; on WebView2 no "held frame above". docs/FEATURES.md Pause / resume row; docs/DECISIONS.md D-044
  amendment (approved by the maintainer on 2026-11-30 after the release-build eye check)
oracle_type: specified for the mechanism (log order: above before freeze, release >= 1 s after the resume and after the
  frames answer; held frame kept when no frames come) + implicit/maintainer's eye for the on-screen absence of black (the
  screen cannot be captured; the PrintWindow probe is blind to the blink at this time scale)
verification:
  part_1:
    target_test: { result: pass, runs: "green 3/3, red without the fix (regr-red2)" }
    human_verify: { stays_black: "pass (maintainer, release build, Voxel Heat on CEF, 5 cycles, 2026-11-30): picture comes back, every later pause frame=1.0" }
  part_2:
    target_test: { result: pass, runs: "a_heavy_pause_suspends_a_web_theme_on_cef green 3/3 + 1/1 with the maintainer's CEF switches; red with the overlay off (b-regr-red-noabove)" }
    mutation_check: { result: pass, reason_if_skipped: "Stryker does not apply to Rust: manual mutants", mutant_killed: "M3 overlay off -> desktop test fails; M4 release ignores the frames answer -> heavy unit test fails; v1's pixel check (always true under the overlay) shown wrong by W3/d3" }
    no_op_deletion: { result: pass, deletion_justified_by_rca: "n/a (additive; v1's DesktopSurface::engine_shows_picture was removed before it shipped)" }
    adjacent_tests: { result: pass, suites_run: ["cargo fmt --check", "cargo clippy --workspace --all-targets -D warnings", "cargo test --workspace", "portal.rs a_heavy_pause_suspends_a_web_theme_on_webview2", "portal.rs a_heavy_pause_keeps_the_picture_and_releases_mpv", "portal.rs a_heavy_resume_on_mpv_keeps_the_held_frame_until_the_first_frame (H1 clip)", "desktop GIF Heavy x2 (temporary test, gif-anim)"] }
    revert_and_reconfirm: { result: pass, bug_returned_on_revert: "behavioural revert (overlay off): the desktop test fails; the on-screen blink itself is not measurable here", fixed_on_reapply: true }
    release_build: "cargo build --release --workspace, target/release/sucrose.exe 2026-11-30 04:28:14Z, working tree over 518d0a9d"
    re_checked_before_commit: "cargo fmt --all --check, cargo clippy --workspace --all-targets -D warnings and cargo test --workspace again on the committed tree (2346 passed, 0 failed, 65 ignored; c-*.log), because five Rust files and portal.rs were touched after b-clippy / b-workspace-test"
    human_verify: { blink: "pass (maintainer, release build 04:28:14Z, Voxel Heat on CEF, two full resume cycles plus a third pause, 2026-11-30): Q1 no black at all at the resume; Q2 the ~1 s still picture after each return accepted; Q3 the D-044 amendment approved as written. Log per cycle: held frame above -> heavy pause frame=1.0 -> frozen=true; heavy resume -> the page produces frames again (+0.051 / +0.016 s) -> held frame released after_ms=997 / 1007; no WARN, ERROR or panic" }
    guardrail_verdict: accepted
residual: after a CEF Heavy resume the picture stays still for about a second (the held frame) before the page moves on;
  before, the live page showed after ~0.1 s with the blink. CEF's Heavy private bytes are not below its Light ones (open
  since 04-71, not this session)
  On the maintainer's first pause the Heavy step ran 2.9 s after "held frame above the engine" (later pauses 1 ms): not
  from our code (see the last Evidence entry; the OS started the short-lived heavy-pause thread late), nothing visible,
  noted and not fixed
observation: the PrintWindow capture of a child window is the composed picture in its rectangle, siblings above it
  included (W3), so no pixel check can see an engine window under the held frame; and PrintWindow sampling (28-95 ms per
  surface) does not catch CEF's show-to-first-frame black reliably (3 of 6, 1 of 8, then 0 of 24 runs without the fix)
commits: [518d0a9d (part 1), 7ccd28b5 (part 2)]
files_changed: [crates/sucrose-engine-cef/src/browser.rs, apps/sucrose/tests/portal.rs, docs/FEATURES.md (part 1, 518d0a9d);
  crates/sucrose-platform/src/os_windows/surface.rs, crates/sucrose-platform/src/unsupported.rs,
  crates/sucrose-engine/src/engine.rs, crates/sucrose-engine-cef/src/engine.rs, crates/sucrose-engine-cef/src/browser.rs,
  apps/sucrose/src/render/heavy.rs, apps/sucrose/tests/portal.rs, docs/FEATURES.md, docs/DECISIONS.md (part 2)]
perf01_note: these checks re-prove 04-71 step H3 on the fixed builds; together with H1 (mpv-heavy-resume-black-gap) they let the maintainer mark PERF-01 Complete in the 04-71 SUMMARY addendum (2026-11-30)
