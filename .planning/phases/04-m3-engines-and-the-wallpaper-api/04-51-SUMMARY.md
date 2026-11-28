---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 51
subsystem: properties-audio
tags: [properties, audio-sessions, volume, mute, url, web, follower, wasapi, prop-05, desk-02]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-48..04-50: PropertiesHost, ApplyProperty, PropertiesKind, kind_for, Assignment.properties (PROTOCOL_VERSION 14), the mpv set with the D-06 volume; Round A/B: the web engines, the roles of a Duplicate group (SetRole)"
provides:
  - "crates/sucrose-platform: Capabilities.audio_session_volume, Platform::set_process_tree_volume, audio::{descendants, clamp_level}, os_windows/audio_session.rs (the sessions of the renderer's own process tree)"
  - "crates/sucrose-engine-web pages: sucrose_set, SucroseLevels, sucrose_levels, apply_sucrose_change, properties-sucrose.json (muted, then volume)"
  - "service: PropertiesKind::Sucrose (URL wallpapers and Web themes without their own file, on CEF and WebView2); Assignment.properties_kind, PROTOCOL_VERSION 15"
  - "renderer: render/audio.rs (audio_level, AudioController: a worker thread only while a level is set, re-applied every 2 s, full volume given back); a follower of a group is muted whatever page it shows"
  - "fixture theme tone; integration tests ..._on_cef and ..._on_webview2; log lines: audio level applied, audio level restored"
affects: [04-52, 04-56, PROP-05, DESK-02]
requirements-completed: []
actuals:
  tokens: 23200
  tasks: 2
  commits: 4
plan_head_before: 82140336b7eb4435fc3d6e60f16a7c5dc0a9e5c4
plan_head_after: 41c454deea022df912ae1b59b20e0a3828afcbb4
tech-stack:
  added: []
  patterns: ["the process tree is a pure function over one (pid, parent) snapshot, tested without the OS; the Windows module only takes the snapshot and sets the sessions", "the controller is tested with a recording Platform: no thread when nothing is set, restore once, no call after Unsupported"]
key-files:
  created:
    - crates/sucrose-platform/src/audio.rs
    - crates/sucrose-platform/src/os_windows/audio_session.rs
    - crates/sucrose-engine-web/src/pages/properties-sucrose.json
    - apps/sucrose/src/render/audio.rs
    - apps/sucrose/tests/fixtures/web-themes/tone/SucroseInfo.json
    - apps/sucrose/tests/fixtures/web-themes/tone/index.html
  modified:
    - crates/sucrose-platform/Cargo.toml
    - crates/sucrose-platform/src/lib.rs
    - crates/sucrose-platform/src/os_windows.rs
    - crates/sucrose-engine-web/src/pages.rs
    - crates/sucrose-engine-web/tests/pages.rs
    - crates/sucrose-ipc/src/protocol.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/service/properties.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/tests/portal.rs
    - docs/FEATURES.md
key-decisions:
  - "The Sucrose set is the renderer's: for a Sucrose assignment the renderer clears Assignment.properties before it starts the web engine and reads the working copy itself, so the page never gets a property call for muted or volume"
  - "A renderer with no Sucrose set and no follower role is never touched (the global volume of a Web theme's own page stays PLAY-02, Round D); a follower is muted whatever its page"
  - "Level 0 is applied as volume 0 and mute on; a set that returns to full volume gives the sessions 1.0 and unmuted once and the timer stops"
  - "The controller gives the sessions their full volume back when the renderer ends (stop before the engine is dropped), because Windows keeps a session's volume per application for its next session"
  - "COM on the calling thread tolerates an apartment that is already set (RPC_E_CHANGED_MODE): the session interfaces are free-threaded"
status: complete
coverage:
  - id: D1
    description: "URL wallpapers and Web themes without their own file have the Sucrose set (muted, then volume 0..100 step 1 default 100) that the editor opens as kind Sucrose, kept in Properties/<Theme>Sucrose and never written into the theme folder"
    requirement: PROP-05
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-web/tests/pages.rs the_sucrose_set_* and the_levels_*; apps/sucrose service::properties::tests the_kind_of_a_working_copy_follows_the_wallpaper_type_and_the_engine, the_sucrose_set_opens_from_the_built_in_set_and_its_changes_stay_in_its_own_copy"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs the_sucrose_volume_of_a_web_theme_without_properties_reaches_its_audio_sessions_on_cef and _on_webview2 (OpenProperties kind Sucrose, Properties/toneSucrose holds value 50, no SucroseProperties.json in the theme folder, no 'property not applied')"
        status: pass
    human_judgment: false
  - id: D2
    description: "The set is applied to the renderer's own audio sessions at the start and on every change, again within 2 s for a session the page opens later; at full volume nothing is set and no thread runs"
    requirement: PROP-05
    verification:
      - kind: unit
        ref: "render::audio::tests (level rules, no thread at full volume, re-apply every period, mute, restore once, Unsupported tried once, stop restores, a change of another key is not taken); sucrose-platform audio::tests (the tree)"
        status: pass
      - kind: integration
        ref: "both tone tests: after ChangeProperty volume 50 the renderer log has 'audio level applied sessions=1 level=0.50' on CEF (sucrose.exe sessions) and on WebView2 (msedgewebview2.exe sessions), run on DISPLAY1 and DISPLAY9"
        status: pass
    human_judgment: true
    rationale: "That the tone really gets quieter is proven by the session count and the OS call, not by ears; the final Round C checkpoint 04-56 is where the maintainer listens"
  - id: D3
    description: "Only the master of a Duplicate group plays sound for Web and URL pages; a follower's sessions are muted whatever page it shows"
    requirement: DESK-02
    verification:
      - kind: integration
        ref: "both tone tests on two monitors (DISPLAY1 master 'audio level applied sessions=1 level=0.50', DISPLAY9 follower 'sessions=1 level=0.00'); the test asserts every renderer's last level matches its last role"
        status: pass
      - kind: unit
        ref: "render::audio::tests a_follower_is_silent_with_or_without_a_set, a_follower_is_muted_whatever_page_it_shows_and_a_promotion_gives_the_sound_back"
        status: pass
    human_judgment: true
    rationale: "Hearing one sound from two monitors is for 04-56; DESK-02 completes in Round E"
  - id: D4
    description: "Only the renderer's own process tree is changed; a page with no session or a session that ends is not an error; an OS without per-process sessions reports it once"
    requirement: PROP-05
    verification:
      - kind: unit
        ref: "sucrose-platform audio::tests (a process outside the root's chain, a cycle, id 0, duplicates), os_windows::tests (a process that plays nothing gives Ok(0), id 0 is refused); render::audio::tests a_page_that_opens_no_session_*, where_the_os_cannot_set_session_volumes_*"
        status: pass
    human_judgment: false
duration: ~27 min
completed: 2026-11-28
---

# Phase 4 Plan 51: The Sucrose mute and volume set Summary

**URL wallpapers and Web themes without their own file have a mute and volume (the Sucrose set, D-06) that the renderer applies to the audio sessions of its own process tree on CEF and WebView2, and a follower of a Duplicate group is muted the same way; one real run on DISPLAY1 and DISPLAY9 showed the master at 0.50 and the follower at 0.00 on both engines.**

## Performance

- **Duration:** about 27 min
- **Tasks:** 2 (4 commits: the RED test commit, the implementation, the FEATURES row, a test fix)
- **Files modified:** 17 (6 created)

## Accomplishments

- `descendants(root, [(pid, parent)])` works out the process tree from one snapshot (cycle-safe, never a process the chain does not reach, id 0 never a root); `set_process_tree_volume` lists the default render device's sessions and sets volume and mute of those whose process is in the tree; a session that ends meanwhile is skipped; no render device or no session gives 0, not an error.
- The Sucrose set (muted, then volume with its English text and help) is `PropertiesKind::Sucrose` for URL on either web engine and Web without a file; the editor opens it, the host keeps it in `Properties/<Theme>Sucrose`.
- `AudioController` owns one worker thread that exists only while a level is wanted (level = WallpaperVolume x volume / 100, 0 for mute or a follower), re-applies every 2 s, gives 1.0 and unmuted back once when the set returns to full volume or the renderer ends, and stops trying where the OS says Unsupported.
- Both integration tests ran green on the maintainer's machine with a quiet tone (0.02 gain): the master of the two-monitor group logged `audio level applied sessions=1 level=0.50`, the follower `level=0.00`, and Remove Wallpaper made every renderer log `audio level restored`.

## Task Commits

1. **Task 1 (tracer): the Sucrose volume of a Web theme without properties reaches its audio sessions** - `e5fe0be8` (test, RED: stubs, 7 platform, 3+ engine-web, 1 protocol, 6 service and render tests failed on their assertions), `64cbe082` (feat, GREEN), `41c454de` (fix, a wrong expectation in the log-reader test, see Deviations)
2. **Task 2: the Sucrose set in FEATURES** - `d991ff63` (docs)

**Plan metadata:** the commit of this SUMMARY with STATE.md and ROADMAP.md.

## Files Created/Modified

See the front matter. Line endings: `file().text()` of the REPL drops CR, so my first edits turned `render.rs`, `protocol.rs` and the platform `lib.rs` to LF; I noticed before the first commit and restored CRLF (`render.rs`, `protocol.rs`, platform `lib.rs`, `Cargo.toml`, the two new platform files, `docs/FEATURES.md`, no newline after its last line, checked `w/crlf`). `cargo fmt` rewrote `os_windows.rs` (LF in the repository) to CRLF; it was put back to LF each time. Service files, `engine-web`, tests and `render/audio.rs` are LF. A first blanket `sed` left a lone CR at the end of `Cargo.toml` (no final newline): git saw `w/-text`; removed. HEAD count of `Sucrose set` in FEATURES was 2, now 3.

## Decisions Made

See `key-decisions`. None reopens an Accepted entry of docs/DECISIONS.md.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The log-reader unit test expected the wrong lines**
- **Found during:** final `cargo xtask ci` (the test sits in the integration test file, which my filtered runs never executed)
- **Issue:** `the_applied_audio_level_is_read_from_the_renderer_log` expected the line with `sessions=0` to be left out; the reader returns it and the callers filter
- **Fix:** the test says what the reader returns
- **Files modified:** apps/sucrose/tests/portal.rs
- **Commit:** 41c454de

**2. [Rule 2 - Missing critical functionality] The sessions are given their full volume back, and the tests end gracefully**
- **Found during:** Task 1, the first integration run (a read-only look at `HKCU\Software\Microsoft\Internet Explorer\LowRegistry\Audio\PolicyConfig\PropertyStore` before and after)
- **Issue:** Windows keeps the volume of an application's session for that application's next session. After the first run the entries of `msedgewebview2.exe` (the shared WebView2 Runtime executable) and of the dev `sucrose.exe` held volume 0.0 and 0.5, so a later web wallpaper, or another WebView2 application, would have started at that level. The plan said nothing is set at full volume and did not mention giving anything back.
- **Fix:** the controller gives the sessions 1.0 and unmuted when a set returns to full volume and when the renderer ends (stop before the engine is dropped); the two integration tests end with Remove Wallpaper and wait for `audio level restored` in every renderer log. After the final run both entries were back at 1.0 (checked in the registry; nothing was written there by me).
- **Files modified:** apps/sucrose/src/render/audio.rs, apps/sucrose/src/render.rs, apps/sucrose/tests/portal.rs
- **Commit:** 64cbe082

**3. [Rule 1 - Bug] The tone test expected every renderer at 0.50**
- **Found during:** Task 1, the first run on two monitors (one Duplicate group)
- **Issue:** the follower is muted by design (0.00), so only the master reaches 0.50
- **Fix:** the test checks the master's last level is 0.50, every follower's 0.00, and at least one 0.50
- **Commit:** 64cbe082

---

**Total deviations:** 3 auto-fixed (2 bugs in tests, 1 missing critical behaviour)
**Impact on plan:** none on scope; deviation 2 changes one rule of the plan (see the risk below).

## Issues Encountered

- The first CEF run of the tone test failed once with `no properties document arrived` (the service had answered; the test client timed out waiting); the next three runs passed. Not reproduced; treated as a flaky wait under load, as the orchestrator listed.
- Level 0 on a `SetMasterVolume` is applied together with mute on; a later non-zero level sets mute off in the same call.

## Risk for /gsd-verify-work and the maintainer (not fixed here)

- **The session volume is remembered by Windows per executable and device**, and `msedgewebview2.exe` is shared by every application that uses this WebView2 Runtime. While a Sucrose web wallpaper has a level set (a muted follower, a volume below 100), a new session of another WebView2 application can start at that level, and a renderer that is killed (crash, `taskkill`, the test harness's `child.kill`) leaves the last level behind until the next Sucrose run that sets it back. The plan's "other applications' sessions are never touched" holds for the sessions it changes, not for what Windows remembers. A kill-safe alternative exists for the mute half (CEF `SetAudioMuted`, WebView2 `IsMuted`, per page) but not for a 0..100 volume; choosing it is a design decision for the maintainer, not made here.
- The integration tests start a real service and must be run one at a time (`--test-threads=1`); the plan's verify command did not say so and runs the two together.

## Known Stubs

None.

## Threat Flags

| Flag | File | Description |
|------|------|-------------|
| threat_flag: persisted-session-volume | crates/sucrose-platform/src/os_windows/audio_session.rs | Windows persists a session's volume and mute per executable and device, so a level set for the renderer's sessions outlives the process and is shared with other users of the same executable (see the risk above) |

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 04-52 can use `Capabilities.audio_session_volume` and the controller; the follower rule now also covers Web and URL pages.
- PROP-05 and DESK-02 stay open as the Round C requirement map says; 04-56 marks them. Not checked by ear: the tone, one sound from two monitors, the editor's Volume slider (04-56).

## Self-Check: PASSED
