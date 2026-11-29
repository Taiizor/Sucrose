---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 67
subsystem: sound-rules
tags: [global-volume, page-mute, cef, webview2, audio-sessions, volume-level, round-d, play-02]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "the AudioController and the per-process audio session volume of 04-51, the pause state of 04-66, the tone fixture"
provides:
  - "Engine::set_page_mute (default Unsupported); CefHost::set_audio_muted (SetAudioMuted) and Host::set_muted (ICoreWebView2_8::SetIsMuted), both queued to the surface thread"
  - "render::audio::{AudioState, audio_state} replacing audio_level: a page mute for a follower, a global volume of 0, a muted set and a set volume of 0; a session level only above 0 and below 1; never a session mute"
  - "AudioController owns the web engine's volume and mute: it tells the engine the volume the user hears (0 while silenced) and the mute, and logs page muted"
  - "page::volume_reruns_compatible: a volume change re-runs the compatible calls of a theme page, so VolumeLevel follows the volume"
  - "fixture tone-props and the ignored tests the_global_volume_reaches_a_theme_with_its_own_properties_on_cef and _on_webview2"
  - "D-045 Web wallpapers are muted per page"
affects: [04-71]
requirements-completed: []
commits: 4
plan_head_before: f6d6769a584a172528c261e5bf13d26ac1f25d3d
plan_head_after: da796e0b6776bc9c20eb601c143318594157bba1
actuals:
  tokens: 11400
  tasks: 3
  commits: 4
tech-stack:
  added: []
  patterns: ["one controller decides the page mute, the engine volume and the session level from one pure function (audio_state), so the rules are tested without a browser or an OS", "a mute is a property of the page, never of the shared executable's audio session"]
key-files:
  created:
    - apps/sucrose/tests/fixtures/web-themes/tone-props/SucroseInfo.json
    - apps/sucrose/tests/fixtures/web-themes/tone-props/SucroseProperties.json
    - apps/sucrose/tests/fixtures/web-themes/tone-props/index.html
  modified:
    - apps/sucrose/src/render/audio.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/tests/portal.rs
    - crates/sucrose-engine/src/engine.rs
    - crates/sucrose-engine-cef/src/engine.rs
    - crates/sucrose-engine-cef/src/browser.rs
    - crates/sucrose-engine-webview2/src/engine.rs
    - crates/sucrose-engine-webview2/src/host.rs
    - crates/sucrose-engine-web/src/page.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md
key-decisions:
  - "D-045: every web mute (follower, muted set, set volume 0, global volume 0) is the engine's own per-page mute; no session is ever muted and each session call clears a mute an earlier run left"
  - "The audio controller, not the IPC handler, tells a web engine its volume: for a theme page it is the volume the user hears (global times the set's volume, 0 while silenced) so the compatible VolumeLevel call carries it; a generated page keeps the global volume and its own audio flag, its sessions are left alone"
  - "An unsupported session API (non-Windows) no longer stops the page mute: only the session part is skipped"
requirements: [PLAY-02]
duration: 14 min
completed: 2026-11-29
status: complete
coverage:
  - id: D1
    description: "A global volume of 50 lowers a Web theme's own page (sessions of the renderer's process tree at 0.50) and 0 mutes the page with the engine's own mute and sets no session level, on CEF and WebView2"
    requirement: PLAY-02
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#the_global_volume_reaches_a_theme_with_its_own_properties_on_cef"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#the_global_volume_reaches_a_theme_with_its_own_properties_on_webview2"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/render/audio.rs#a_global_volume_of_zero_mutes_the_page_and_sets_no_session_level"
        status: pass
    human_judgment: true
    rationale: "The runs prove the OS session call (level=0.50) and that the page mute was issued (page muted muted=true); that the tone is really quieter and silent to the ear, and that SetAudioMuted and IsMuted silence the page, is the maintainer's listen at 04-71"
  - id: D2
    description: "Every web mute is a per-page mute and no session mute is ever set; a generated page keeps its own volume"
    requirement: PLAY-02
    verification:
      - kind: unit
        ref: "apps/sucrose/src/render/audio.rs#silence_is_a_page_mute_and_never_a_session_level"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/render/audio.rs#mute_silences_the_page_without_a_session_mute_and_unmuting_gives_the_set_volume_back"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs#the_sucrose_volume_of_a_web_theme_without_properties_reaches_its_audio_sessions_on_cef and _on_webview2 (master 0.50, follower page muted with no level line)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The VolumeLevel compatible call carries the volume the user hears, 0 while silenced, and runs again when it changes"
    requirement: PLAY-02
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-web/src/page.rs#the_volume_level_call_carries_the_volume_the_engine_holds_and_follows_it"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-cef/src/engine.rs and crates/sucrose-engine-webview2/src/engine.rs#a_volume_command_gives_a_theme_page_its_volume_level_again"
        status: pass
    human_judgment: true
    rationale: "The pump arm that re-runs the templates cannot be built without a browser; it is the same push a loop change triggers and no run read the page's VolumeLevel value"
  - id: D4
    description: "Edge cases: at 100 percent with no set nothing is changed and no thread runs; a repeated equal volume changes nothing; quick changes apply in arrival order and the last wins"
    requirement: PLAY-02
    verification:
      - kind: unit
        ref: "apps/sucrose/src/render/audio.rs#a_renderer_at_full_volume_that_plays_the_sound_has_no_thread_makes_no_call_and_tells_the_page_nothing, quick_changes_apply_in_arrival_order_and_the_last_one_wins"
        status: pass
    human_judgment: false
---

# Phase 4 Plan 67: The global volume on web pages and per-page mutes Summary

**The global wallpaper volume now reaches a Web theme's own page and a URL page through the renderer's audio sessions on both web engines, and every web mute (follower, muted set, a level of 0) is CEF's SetAudioMuted or WebView2's IsMuted instead of a session mute, so a killed renderer leaves no mute behind (D-045).**

## Performance

- **Duration:** 14 min
- **Started:** 2026-11-29T16:15:00Z
- **Completed:** 2026-11-29T16:30:00Z
- **Tasks:** 3
- **Files modified:** 14 (3 new)

## Accomplishments

- `audio_state(global, set, follower, page_applies)` replaces `audio_level`: the page is muted for a follower, a global volume of 0, a muted set and a set volume of 0 (no session level then); otherwise the sessions get global times the set's volume while that is below 1; a generated page gets no session level. The platform call always passes muted=false, which also clears a mute an earlier run left.
- `Engine::set_page_mute` (default Unsupported) is queued to the surface thread in both web engines and runs `BrowserHost::set_audio_muted` (CEF) or `ICoreWebView2_8::SetIsMuted` (WebView2). The controller calls it only on a change and logs `page muted muted=`.
- The controller owns the web engine's volume: SetVolume and the master promotion go through it, it tells a theme page the volume the user hears (0 while silenced) and a generated page the global volume, and an equal volume changes nothing (no thread, no engine call at 100 percent with no set).
- A volume command re-runs the compatible calls of a theme page on both pumps, so `VolumeLevel` follows the volume; a generated page still gets its volume call.
- New fixture `tone-props` (a quiet tone with a SucroseProperties.json of its own). The two new ignored tests, run on this machine on two monitors, logged: with WallpaperVolume 50 the master set its sessions to 0.50 and the follower muted its page with no level line; with WallpaperVolume 0 every page logged `page muted muted=true` and no `audio level applied` line appeared. The renderer lines were `engine started engine="Cef"` and `engine="WebView2"`. The two 04-51 tone tests were updated (follower: page muted instead of level 0.00; every renderer that set its sessions restores them) and pass.
- D-045 and the Global volume, per-wallpaper volume and SucroseCompatible rows of docs/FEATURES.md.

## Task Commits

1. **Task 1 (tracer): the global volume and the page mute** - `7b8e3575` (feat; RED was a stub of audio_state, 16 of 28 audio tests failed, see Deviations)
2. **Task 2: VolumeLevel follows the volume the user hears** - `100172f2` (feat)
3. **Task 3: D-045 and FEATURES** - `41ee14f6` (docs)
4. **Clippy fix for the new test's engine line print** - `da796e0b` (test)

**Plan metadata:** the commit after this SUMMARY (docs: complete plan)

## Files Created/Modified

See key-files above. `docs/DECISIONS.md` got D-045 before the orchestrator's D-046.

## Decisions Made

See key-decisions; D-045 is recorded in docs/DECISIONS.md.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] clippy print_stderr on the new test**
- **Found during:** the final `cargo xtask ci`
- **Issue:** the engine line the plan asks every new ignored test to print (`eprintln!`) is denied by `-D warnings`.
- **Fix:** `#[allow(clippy::print_stderr)]` on the helper, as the other tests in portal.rs do.
- **Files modified:** apps/sucrose/tests/portal.rs
- **Committed in:** da796e0b

### Smaller departures

- `crates/sucrose-engine-web/src/page.rs` was not in the plan's file list: `volume_reruns_compatible` and its tests sit there so both pumps share the one rule.
- The controller takes the engine (an `Arc<dyn Engine>` it gives up in `stop`) and owns the web engine's volume; `render.rs` routes SetVolume and the master promotion through it for web engines. The plan named only set_page_mute and the state rules; VolumeLevel needs the effective volume to reach the page from one place.
- The TDD red step was a stub of `audio_state` (16 of 28 audio tests failed, observed), committed together with the implementation, as in 04-65 and 04-66. `gsd check tdd-red-evidence` does not read cargo test output, so no RED record was classified.
- The pump arm that re-runs the compatible templates cannot be unit-tested without a browser; the tests cover the queue, the held volume, the shared rule and the VolumeLevel call.

---

**Total deviations:** 1 auto-fixed (1 blocking), 4 smaller departures
**Impact on plan:** none on scope.

## Issues Encountered

None. `cargo xtask ci` passed (exit 0). The four tone tests passed on the first run (24 s); no process of mine is left (tasklist showed no sucrose.exe).

## Findings flagged for /gsd-verify-work and 04-71

- Not checked by ear or by the OS mixer: that the tone really gets quieter at 50 and silent at 0 on both engines, and that CEF's `SetAudioMuted` and WebView2's `IsMuted` take effect on a playing page (only the session call and the `page muted` line are proven).
- Not checked: that the page's `VolumeLevel` value changes in the page after a volume change (the pump arm is untested against a browser).
- Not checked: a mute that must survive a page navigation or reload (CEF and WebView2 keep the mute on the browser, not read back).
- Not checked: that Windows keeps no mute after a killed renderer (the design makes none; no kill run).

## Known Stubs

None.

## Threat Flags

None. No new endpoint or file access; T-04-146 and T-04-147 are mitigated (no session mute, only the renderer's own process tree).

## Next Phase Readiness

04-68 can build on the controller (the focus and other-application sound rules reach the page through the same mute and level). PLAY-02 stays partial until Round E (libVLC, Media Foundation) and is marked only by 04-71.

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-29*

## Self-Check: PASSED

All created files exist and the four commits are ancestors of HEAD.
