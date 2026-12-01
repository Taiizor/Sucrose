---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 89
subsystem: web-engine-volume
tags: [gap-closure, FLAG-04-51, T-04-193, D-045, webview2, page-script, audio-sessions]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-88: HEAD 707730cb; 04-86: the audio controller with replace_set_levels"
provides:
  - "PAGE_VOLUME_SHIM (PageVolume.js), page_volume_shim(level) and page_volume_script(level) in sucrose-engine-web"
  - "WebView2: a document-created registration of the shim for theme pages, registered again with every new level (Host::set_page_volume)"
  - "VolumeAt { Sessions, GeneratedPage, PageScript } replacing the page_applies flag of the audio controller"
  - "The tone-frame fixture and three WebView2 desktop tests that read the session levels and peaks of the service tree"
affects: [04-91, verify-work, phase-4-verification]
plan_head_before: 707730cb186bbe962d68f6dca228eed3b39fc397
plan_head_after: 5527dd6afa73173a97669a44c90bacf7d48dc1c2
actuals:
  tokens: 24881
  tasks: 3
  commits: 3
tech-stack:
  added: []
  patterns:
    - "A level that cannot be restored after a kill is never set on a shared executable's session: it is applied inside the page and the sessions stay at full level"
    - "A document-created script is registered again with the current level and the older registration removed, so documents that start later begin at the current level"
key-files:
  created:
    - crates/sucrose-engine-web/src/pages/PageVolume.js
    - apps/sucrose/tests/fixtures/web-themes/tone-frame/SucroseInfo.json
    - apps/sucrose/tests/fixtures/web-themes/tone-frame/index.html
    - apps/sucrose/tests/fixtures/web-themes/tone-frame/frame.html
  modified:
    - crates/sucrose-engine-web/src/pages.rs
    - crates/sucrose-engine-web/tests/pages.rs
    - crates/sucrose-engine-webview2/src/engine.rs
    - crates/sucrose-engine-webview2/src/host.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/render/audio.rs
    - apps/sucrose/tests/portal.rs
    - apps/sucrose/tests/common/mod.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md
key-decisions:
  - "D-045 amended (no new D-id, 2026-12-02, 04-89, FLAG-04-51): a WebView2 theme page gets the 0..100 level from Sucrose's page script and keeps its msedgewebview2.exe sessions at full level; CEF and the generated pages are unchanged; no session is ever muted"
requirements-completed: []
coverage:
  - id: D1
    description: "A WebView2 theme page (Web) plays at the Sucrose volume while every session of the renderer tree stays at level 1.00 and none is muted; the peak at 30 is 0.30 of the peak at 100"
    requirement: PLAY-02
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/portal.rs#the_sucrose_volume_of_a_web_theme_without_properties_reaches_the_page_on_webview2"
        status: pass
    human_judgment: false
  - id: D2
    description: "An audio element inside a frame follows the level (tone-frame fixture), and a renderer that starts at 30 plays at 30 from its first sound (the document-created script carries the level)"
    requirement: PLAY-02
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/portal.rs#a_webview2_page_in_a_frame_plays_at_the_wallpaper_volume_with_its_sessions_at_full_level"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/portal.rs#the_global_volume_reaches_a_theme_with_its_own_properties_on_webview2"
        status: pass
    human_judgment: false
  - id: D3
    description: "The audio controller keeps the sessions of a PageScript renderer at full level, tells the engine the heard volume and keeps the mute rules (factor 1 at 100, page mute and factor 0 at 0, for a follower and a muted set)"
    requirement: PROP-05
    verification:
      - kind: unit
        ref: "apps/sucrose/src/render/audio.rs#the_page_script_keeps_the_sessions_at_full_level_and_tells_the_engine_the_heard_volume"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-web/tests/pages.rs#the_page_volume_shim_starts_at_its_level_and_defines_one_hidden_name"
        status: pass
    human_judgment: false
  - id: D4
    description: "CEF keeps the level on its sessions (the tone fixture reads 0.50 for a set volume of 50)"
    requirement: PLAY-02
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/portal.rs#the_sucrose_volume_of_a_web_theme_without_properties_reaches_its_audio_sessions_on_cef"
        status: pass
    human_judgment: false
  - id: D5
    description: "A renderer killed with its service leaves no lowered level on msedgewebview2.exe (the unattended U5 of 04-91 repeats it on the release build)"
    requirement: PLAY-02
    verification: []
    human_judgment: true
    rationale: "The kill-with-the-service case is measured by 04-91 U5 on the release build; this plan proves the sessions are never lowered while the renderer runs"
duration: 18 min
completed: 2026-12-02
status: complete
---

# Phase 4 Plan 89: WebView2 page volume Summary

**A WebView2 wallpaper now plays at the chosen volume through a page script (media elements and Web Audio, in every frame) while its shared msedgewebview2.exe sessions stay at level 1.00, so a renderer killed with its service leaves no lowered level behind.**

## Performance

- **Duration:** 18 min
- **Started:** 2026-12-01T21:22:20Z
- **Completed:** 2026-12-01T21:41:00Z
- **Tasks:** 3
- **Files modified:** 14 (4 new)

## Accomplishments

- `PageVolume.js`: wraps the `volume` accessor of `HTMLMediaElement` (the page's value is kept per element and read back unchanged, the native volume is value times factor), tracks elements that play, routes connections to an `AudioContext` destination through one gain node per context, and passes the factor to child frames by postMessage (a frame takes it from its parent window only, holds it to 0..1, and asks its parent once at start). Only the hidden name `window.__SucrosePageVolume` is left in the page.
- WebView2: the shim is a document-created script for Web and URL pages, registered at start with the start level and again at every volume change (`Host::set_page_volume` runs the script in the top document, registers the new shim and removes the older registrations); the engine logs `page volume applied level=<n>`. What a theme reads as `VolumeLevel` is unchanged.
- `VolumeAt` replaces `page_applies`: `render.rs` picks `PageScript` for a WebView2 theme page, `Sessions` for CEF and the players, `GeneratedPage` for the generated pages. A PageScript controller keeps the sessions at full level and tells the engine the volume the user hears.

## Measured on the maintainer's machine (WebView2, quiet 440 Hz fixtures at a gain of 0.02, DISPLAY1 and DISPLAY9)

| Test | Sessions | Level at 100 / at 30 (lowest) | Peak at 100 | Peak at 30 | Ratio |
|---|---|---|---|---|---|
| `the_sucrose_volume_of_a_web_theme_without_properties_reaches_the_page_on_webview2` (tone, Web Audio, top document) | 1 | 1.00 / 1.00 | 0.0200 | 0.0060 | 0.30 |
| `a_webview2_page_in_a_frame_plays_at_the_wallpaper_volume_with_its_sessions_at_full_level` (tone-frame, audio element in a frame) | 1 | 1.00 / 1.00 | 0.0200 | 0.0060 | 0.30 |
| `the_global_volume_reaches_a_theme_with_its_own_properties_on_webview2` (tone-props, WallpaperVolume 100 to 30) | 1 | 1.00 / 1.00 | 0.0200 | 0.0060 | 0.30 |
| the same test, a renderer started at WallpaperVolume 30 (document-created script carries the level) | 1 | 1.00 / 1.00 | 0.0200 (reference) | 0.0060 | 0.30 |

No session was muted in any reading. The CEF tone test still reads its sessions at 0.50 for a set volume of 50 (unchanged). With a WallpaperVolume of 0 every page is muted and no session level is set (the zero half of the global test, unchanged). Logs: `target/gap-04-89-t1.log`, `target/gap-04-89-t2.log`, `target/gap-04-89-ci.log`.

## Task Commits

1. **Task 1 (tracer): the tone fixture plays at the Sucrose volume with its sessions at full level** - `203a5928` (feat)
2. **Task 2: frames and media elements, the tone-frame fixture, late documents, the other volume tests** - `da30b710` (test)
3. **Task 3: the D-045 amendment and the FEATURES sentence** - `5527dd6a` (docs)

**Plan metadata:** the docs commit that follows this file (SUMMARY, STATE, ROADMAP).

Tracer gate: the tracer's `<verify>` is automated-only and was re-run end to end before expanding (passed, `ratio=0.30`).

## Files Created/Modified

- `crates/sucrose-engine-web/src/pages/PageVolume.js` - the page-volume script
- `crates/sucrose-engine-web/src/pages.rs` - `PAGE_VOLUME_SHIM`, `page_volume_shim`, `page_volume_script`
- `crates/sucrose-engine-webview2/src/host.rs`, `engine.rs` - document-created registration, `set_page_volume`, the volume command for theme pages
- `apps/sucrose/src/render/audio.rs`, `render.rs` - `VolumeAt` and where each engine uses it
- `apps/sucrose/tests/portal.rs`, `tests/common/mod.rs`, `tests/fixtures/web-themes/tone-frame/*` - the desktop tests and the frame fixture
- `docs/DECISIONS.md`, `docs/FEATURES.md` - D-045 amendment and the Global volume sentence

## Decisions Made

D-045 amended (not a new decision): see key-decisions. The route and its residuals (sound outside media elements and Web Audio is not scaled; a page can raise its own sound up to its own full volume, T-04-194) were confirmed by the maintainer on 2026-12-01.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] A `pid()` accessor on the test `TestService`**
- **Found during:** Task 1
- **Issue:** the desktop tests read the sessions of the service's process tree, which needs the service's process id; `TestService.child` is private and `apps/sucrose/tests/common/mod.rs` is not in the plan's file list.
- **Fix:** added `TestService::pid()`.
- **Files modified:** apps/sucrose/tests/common/mod.rs
- **Committed in:** 203a5928

**2. [Rule 3 - Blocking] Task 1's commit holds the whole shim, including the frame code, and the global-test WebView2 branch**
- **Found during:** Task 1/2 split
- **Issue:** the shim is one file and its frame handling is not separable from the media and Web Audio code; the global-volume WebView2 branch of `portal.rs` shares the measurement helpers with Task 1's test and sits in the same file as Task 1's hunks, and hunks cannot be split without interactive staging.
- **Fix:** Task 1 committed the shim and the helpers; Task 2's commit adds the tone-frame fixture, the frame test and the late-document check. Task 2's verify ran against the final tree.
- **Committed in:** 203a5928, da30b710

**3. [Rule 2 - Missing critical] A start-at-30 reading for the late-document ordering edge**
- **Found during:** Task 2
- **Issue:** the plan's ordering edge (a document or frame that starts later begins at the current level) was covered by text tests of the script only.
- **Fix:** the WebView2 global-volume test also starts a renderer at WallpaperVolume 30 and checks the peak ratio from its first sound.
- **Files modified:** apps/sucrose/tests/portal.rs
- **Committed in:** da30b710

---

**Total deviations:** 3 (2 blocking, 1 missing critical). **Impact:** none on scope; no production code outside the plan's files.

## Issues Encountered

- `cargo fmt` split an `if let Err(..) = unsafe { .. }` so its SAFETY comment no longer preceded the block (clippy `undocumented_unsafe_blocks`); the call was moved into a `let registered = unsafe { .. };` under the comment.
- Not covered by a test: audio that goes through `createMediaElementSource` is scaled by the gain node and, if the page sets the element's volume too, by the element factor as well; no fixture does that. Other WebView2 applications' sessions were never read or set (the readings are by process id inside the service tree).

## Line endings

`apps/sucrose/tests/portal.rs` was `w/crlf` and was restored to CRLF after each `cargo fmt` (`sed -i 's/\r\?$/\r/'`) before both commits that touch it. `docs/FEATURES.md` stayed CRLF with no final newline (a single-line edit). `docs/DECISIONS.md`, `render.rs`, `audio.rs`, `common/mod.rs`, `pages.rs`, `tests/pages.rs`, `engine.rs`, `host.rs` stayed LF; the new JS and fixture files are LF.

## Requirements

`requirements-completed: []` as the plan says: PLAY-02 and PROP-05 are listed by 04-91, whose unattended U5 reads the session levels of the release build and kills the renderer with its service. Case (1) of the Complete rule holds for this plan's own proofs (all passed); the kill-with-the-service step is 04-91's.

## Threat Flags

None beyond the plan's register (T-04-193 mitigated, T-04-194 and T-04-195 accepted).

## Known Stubs

None.

## Next Phase Readiness

04-90 and 04-91 can build on HEAD. 04-91 U5 should read the `msedgewebview2.exe` session levels of a release build after a kill with the service. Post-plan gate: `cargo xtask ci` exit 0, workspace tests 2581 passed, 0 failed (2576 before, 5 new tests); no Rust Sucrose process is left running.

## Self-Check: PASSED

- FOUND: crates/sucrose-engine-web/src/pages/PageVolume.js, apps/sucrose/tests/fixtures/web-themes/tone-frame/frame.html
- FOUND commits 203a5928, da30b710, 5527dd6a (ancestors of HEAD)
- Acceptance criteria of the three tasks re-run: all pass

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-12-02*
