---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 86
subsystem: engine-vlc-theme-set-on-use
tags: [gap-closure, libvlc, audio-controller, property-set, D-26, D-31, D-045, D-050, G-04-75, WR-01]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-85: LoadSource carries the working copy and theme folder (protocol 17), Engine::apply_theme_set, start_set_reporting on mpv"
provides:
  - "VlcApplier::replace_set, VlcEngine::apply_theme_set and start_set_reporting: a libVLC Use in place returns the picture controls to neutral and the speed to 1.0, then applies the new theme's set"
  - "AudioController::replace_set_levels: the new set's volume and mute reach the sessions and libVLC's track mute at once, never a session mute"
  - "Fleet::refresh_working_copies (WR-01): every respawn starts from the working copy as it is then"
  - "D-050, the FEATURES sentence, the 04-75 status line and the WR-01 disposition"
affects: [04-91, verify-work, phase-4-verification]
plan_head_before: 4567700d30b7bc35351a115343cb9b14434e835e
plan_head_after: 0882e9e4ed1d6580a791f7a6fc31932bf2dad253
actuals:
  tokens: 16000
  tasks: 3
  commits: 4
tech-stack:
  added: []
  patterns:
    - "A theme-set replacement first puts back neutral values, then applies the new set in its order; neutral writes count as restored, not written"
    - "Stored assignments are refreshed from their job on the service's main thread before a respawn, so the renderer's Hello reads the current copy"
key-files:
  created: []
  modified:
    - crates/sucrose-engine-vlc/src/engine.rs
    - crates/sucrose-engine-vlc/src/properties.rs
    - crates/sucrose-engine-vlc/tests/properties.rs
    - crates/sucrose-engine-vlc/tests/player.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/render/audio.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/engines.rs
    - docs/DECISIONS.md
    - docs/FEATURES.md
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/04-REVIEW-DISPOSITION.md
key-decisions:
  - "D-050 (Accepted 2026-12-01): a Use in place carries the new theme's property set; libVLC returns the five adjust options to neutral and the set speed to 1.0, the audio controller takes the new volume and mute"
  - "Applied gained a restored count for the libVLC neutral writes; start_set_reporting mirrors mpv's so the log line needs no second read of the file"
  - "handle_property_request refreshes after every request except ChangeProperty (a change is written by the host's timer, whose arm refreshes after a successful write)"
requirements-completed: []
coverage:
  - id: D1
    description: "A second libVLC theme's set replaces the first in the running player: five picture controls back to neutral, speed back to 1.0, then the new set"
    requirement: PROP-05
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-vlc/tests/properties.rs#replacing_the_vlc_set_puts_the_picture_and_the_speed_back_before_the_new_set"
        status: pass
      - kind: integration
        ref: "crates/sucrose-engine-vlc/tests/player.rs#a_second_set_replaces_the_adjust_values_and_the_speed_of_the_first (ignored, real libVLC: saturation 0 to 1, speed 2 to 1)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The new set's volume and mute reach the audio sessions and libVLC's track mute at once, no session is muted"
    requirement: PROP-02
    verification:
      - kind: unit
        ref: "apps/sucrose/src/render/audio.rs#replacing_the_set_levels_changes_the_session_level_and_the_mute_at_once"
        status: pass
    human_judgment: false
  - id: D3
    description: "A Use between two libVLC themes on the desktop starts one renderer per slot and logs theme set applied from the built-in set, then from the working copy"
    requirement: PROP-02
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#a_use_between_two_vlc_themes_applies_the_second_themes_set"
        status: pass
    human_judgment: true
    rationale: "Whether the picture and the level look and sound right on the maintainer's displays is plan 04-91's check; the log lines prove the set was applied, not how it looks"
  - id: D4
    description: "WR-01: a respawned renderer starts from the working copy made after its first start, and a deleted copy is gone"
    requirement: PROP-02
    verification:
      - kind: unit
        ref: "apps/sucrose/src/service.rs#a_copy_made_after_the_assignment_reaches_the_next_respawn"
        status: pass
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#a_restarted_renderer_starts_from_the_working_copy_made_after_its_start"
        status: pass
    human_judgment: false
  - id: D5
    description: "The other engines are shown: restarting engines hand the new copy through their assignment, the built-in video player gets no working copy"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/service.rs#a_use_that_restarts_hands_the_new_renderer_the_new_themes_working_copy"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/service.rs#the_built_in_video_player_gets_no_working_copy_on_a_use"
        status: pass
    human_judgment: false
  - id: D6
    description: "D-050, the FEATURES sentence, the 04-75 status and the WR-01 disposition are written"
    verification:
      - kind: other
        ref: "grep checks of the task 3 verify command"
        status: pass
    human_judgment: false
duration: 16min
completed: 2026-12-01
status: complete
---

# Phase 4 Plan 86: A libVLC Use applies the new theme's set, and every respawn reads the current copy Summary

**libVLC returns its picture controls and speed to neutral and applies the second theme's set on a Use in place, its audio controller takes the new volume and mute, and the service refreshes every stored assignment's working copy before each respawn (WR-01, D-050).**

## Performance

- **Duration:** 16 min
- **Started:** 2026-12-01T20:34:30Z
- **Completed:** 2026-12-01T20:50:00Z
- **Tasks:** 3
- **Files modified:** 12

## Accomplishments

- `VlcApplier::replace_set` writes contrast, brightness, hue, saturation and gamma back to `Adjust::neutral()` and the set speed to 1.0, then applies the new set in its order; a refused write is named by key. `VlcEngine::apply_theme_set` reads the working copy, else the theme's own file, else the built-in set, and logs `theme set applied` (controls, written, restored, failed, not_applied, from_working_copy), never a value.
- The renderer's `LoadSource` arm hands the new set's `level_values` to `AudioController::replace_set_levels` before the engine takes the picture controls, so the session level follows at once and a muted set mutes libVLC's audio track, never a session (D-045). A Use between two libVLC themes never restarts the renderer (D-26).
- On the pinned libVLC with dummy outputs: saturation 0 and speed 2 from the first set read back 1.0 and 1.0 after the built-in set replaced it. The desktop Use test saw one `engine started engine="Vlc"` per slot and `theme set applied ... written=6 restored=6 failed=0 from_working_copy=false` then `true` on both slots.
- WR-01: `Fleet::refresh_working_copies` sets each stored assignment's `properties` from its slot's job. It runs after a successful flush of the property host, after every property request but a change, and before the exit arm's `restart_after`, `shell_restarted`, `respawn_closed` and `revive_stopped`. The desktop test killed both mpv renderers after the editor made the copy: the second start of each slot read it. With the refresh disabled (a temporary probe, reverted) the same test failed with "the second start of slot 0 did not read the copy".
- The other engines are shown by tests: a web and a GIF job restarted with `restart_with` store an assignment carrying the new copy; the built-in video player's `LoadSource` carries no working copy.
- D-050 added to `docs/DECISIONS.md`; the property-set row of `docs/FEATURES.md` has the gap closure sentence and no longer says a libVLC Use keeps the previous values; the 04-75 entry of `deferred-items.md` is "fixed in code"; WR-01 is `fixed` (04-86) in `04-REVIEW-DISPOSITION.md` (open 69 to 68).

## Task Commits

1. **Task 1: tracer, a second libVLC theme's set reaches the running player** - `0357aabe` (feat)
2. **Task 2: WR-01 refresh before every respawn, the other engines shown, the desktop tests** - `33b03291` (fix: service code and unit tests), `00678777` (test: the two desktop tests)
3. **Task 3: D-050, the FEATURES sentence, the 04-75 status and the WR-01 disposition** - `0882e9e4` (docs)

**Plan metadata:** the docs(04-86) commit that follows this SUMMARY.

## Files Created/Modified

- `crates/sucrose-engine-vlc/src/properties.rs` - `replace_set`, `Applied::restored`, `start_set_reporting`
- `crates/sucrose-engine-vlc/src/engine.rs` - `apply_theme_set`
- `crates/sucrose-engine-vlc/tests/properties.rs`, `tests/player.rs` - ordering, refused-write and real-libVLC tests
- `apps/sucrose/src/render/audio.rs` - `replace_set_levels` and two tests
- `apps/sucrose/src/render.rs` - the LoadSource arm replaces the libVLC levels first
- `apps/sucrose/src/service.rs` - `refresh_working_copies`, its seven call sites, the `Job.properties` doc, five unit tests
- `apps/sucrose/tests/engines.rs` - the two ignored desktop tests and their helpers
- `docs/DECISIONS.md`, `docs/FEATURES.md`, `deferred-items.md`, `04-REVIEW-DISPOSITION.md`

## Decisions Made

- D-050 as the plan says (D-050 was free: `docs/DECISIONS.md` ended at D-049 and plans 04-87 to 04-91 do not name it).
- The refresh after a property request skips `ChangeProperty`: a change is written later by the host's timer, whose arm refreshes after a successful write, so a slider drag does not take the assignments lock per event.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] `Applied::restored` and `start_set_reporting` added to the libVLC crate**
- **Found during:** Task 1
- **Issue:** the plan's log line names `restored` and `from_working_copy`, which libVLC's `Applied` and `start_set` could not report; counting neutral writes in `written` would have hidden whether the new set's own writes took.
- **Fix:** `Applied.restored` counts the neutral writes; `start_set_reporting` (as on mpv) returns the set and whether it came from the copy, and `start_set` calls it.
- **Files modified:** crates/sucrose-engine-vlc/src/properties.rs, crates/sucrose-engine-vlc/src/engine.rs
- **Committed in:** 0357aabe

**2. [Process] Task 2 is marked `tdd="true"` but the service code was written before its unit tests**
- **Issue:** no RED commit precedes the `fix(04-86)` commit for the refresh unit tests.
- **Mitigation:** RED was proven afterwards for the desktop test by disabling the refresh (the test failed on "did not read the copy") and restoring it; the unit tests were not shown red.

---

**Total deviations:** 1 auto-fixed (1 missing critical), 1 process note
**Impact on plan:** no scope change.

## Issues Encountered

- `each_respawn_path_refreshes_the_working_copy_first` drives `respawn_closed`, `shell_restarted` and `revive_stopped` with a supervisor that has begun its shutdown (a spawn fails, nothing starts). It cannot drive the restart after a renderer's exit, the flush arm or `handle_property_request`, which sit in the service's main loop: the exit arm is covered by the desktop kill test, the flush and request calls by `a_copy_made_after_the_assignment_reaches_the_next_respawn` (the refresh itself) and the same desktop test (the flush refresh, since the test passes only if the refresh ran before the kill).
- `cargo xtask ci` and a second `cargo test --workspace --no-fail-fast` each failed one test, `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` (apps/sucrose/tests/portal.rs:1573, "saw its browser process exit within the bound"), the known load-sensitive WebView2 exit-bound test. It passed alone (1 of 1) and in three full runs of the portal test binary (41 passed each). Workspace total of the second run: 2561 passed, 1 failed (that test); fmt and clippy of `cargo xtask ci` passed. The change touches no WebView2 or exit path, but the full workspace run was not green twice in a row; /gsd-verify-work may want one more run.
- No `unsafe` was added; no dependency was added.

## Line endings

All files this plan edited were `w/lf` except `docs/FEATURES.md` (`w/crlf`, no final newline). `cargo fmt` kept the Rust files LF, so no CRLF restore was needed. `docs/FEATURES.md` was edited at byte level (python3 with `-I`): still CRLF, still no final newline, one line changed. Nothing was restored.

## Known Stubs

None.

## Threat Flags

None. T-04-186 is mitigated by the refresh and its tests; T-04-187 is accepted (one lock per flush with a write, per non-change request and per respawn).

## Desktop safety

The desktop tests ran with scratch data folders, the service with its test windows only; no screenshot, no input, no other window touched. Before and after: no `sucrose.exe` or `sucrose-portal.exe` process left.

## Self-Check: PASSED

Commits 0357aabe, 33b03291, 00678777 and 0882e9e4 are ancestors of HEAD; the files and functions named above exist; the acceptance greps pass (replace_set, replace_set_levels, apply_theme_set, refresh_working_copies, D-050, FEATURES sentence, WR-01 row).

## Next Phase Readiness

04-87 onward can build on this. PROP-02 and PROP-05 stay open: plan 04-91 holds the maintainer's Use check on mpv and libVLC, so `requirements-completed` is `[]` here (case 1 of the Complete rule).

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-12-01*
