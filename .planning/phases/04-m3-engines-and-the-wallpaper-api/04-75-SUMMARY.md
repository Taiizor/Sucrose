---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 75
subsystem: engines-libvlc
tags: [round-e, libvlc, properties, customize, prop-05, d-06, d-20]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-74 libVLC with the audio controller on the session level; the mpv property set and PropertyApplier pattern (04-50); the properties host and working copies (04-48..04-51)"
provides:
  - "sucrose_engine_vlc::properties: builtin_set, adjust_value (legacy MapWithPivot, single precision), command, VlcApplier and VlcSink, start_set, level_values, control_from_json"
  - "properties-vlc.json: the legacy VlcProperties set with the D-06 volume right after mute"
  - "PropertiesKind::VlcPlayer (working copy <Theme>VlcPlayer) with kind_for, source_for and source_bytes"
  - "Player::set_adjust, adjust, set_set_speed: picture controls through libVLC's adjust filter, the set's speed kept across a rebuilt media and a Heavy resume"
  - "AudioController::with_engine_set: libVLC's volume and mute are carried on the audio sessions, every other control goes to the player"
  - "Customize for Gif and Video cards whose engine in effect is libVLC"
  - "Ignored desktop test a_brightness_change_reaches_the_running_libvlc_video; shared open_properties and wait_for_copy in tests/common"
affects: [04-81]
plan_head_before: 678fa4dfe8bc8cc3e3ae209cd5536133b9eece33
plan_head_after: 8093d4761b5de83b849031077cc91c2808934b73
actuals:
  tokens: 14500
  tasks: 2
  commits: 4
tech-stack:
  added: []
  patterns:
    - "A player's set is split by owner: the audio controller carries volume and mute on the sessions (libVLC's volume is the session level), the engine applies the picture controls and the speed"
    - "Only the fixed legacy keys act on libVLC; keys are compared as exact ASCII names and no key reaches an option string (T-04-161)"
key-files:
  created:
    - crates/sucrose-engine-vlc/src/properties.rs
    - crates/sucrose-engine-vlc/src/properties-vlc.json
    - crates/sucrose-engine-vlc/tests/properties.rs
  modified:
    - crates/sucrose-engine-vlc/src/engine.rs
    - crates/sucrose-engine-vlc/src/player.rs
    - crates/sucrose-engine-vlc/src/lib.rs
    - crates/sucrose-engine-vlc/Cargo.toml
    - crates/sucrose-engine-vlc/tests/player.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/render/audio.rs
    - apps/sucrose/src/service/properties.rs
    - apps/sucrose/tests/engines.rs
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose-portal/src/library/card.rs
    - apps/sucrose-portal/src/dialogs/display.rs
    - docs/FEATURES.md
    - Cargo.lock
key-decisions:
  - "volume and mute are not written to libVLC: the controller (new with_engine_set flag) gets the set's start values from the working copy and carries them on the sessions; mute is the legacy key, which the controller maps to its muted; the engine answers the other keys. No new D- id was needed"
  - "The set's speed is kept in the Player and put back after every rebuilt media and Heavy resume (a new input starts at rate 1); the picture values persist in libVLC itself (measured)"
requirements-completed: []
duration: "20 min"
completed: 2026-11-30
status: complete
coverage:
  - id: D1
    description: "A libVLC Gif or Video theme has the legacy VLC set with the D-06 volume right after mute, or the theme's own file"
    requirement: PROP-05
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-vlc/tests/properties.rs#the_built_in_set_lists_the_legacy_keys_in_order_with_the_volume_right_after_mute"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/service/properties.rs#the_vlc_set_is_the_themes_own_file_else_the_built_in_set_with_the_volume_after_mute"
        status: pass
    human_judgment: false
  - id: D2
    description: "Values reach libVLC with the legacy mapping, clamped, fixed keys only; speed survives a rebuilt media and a Heavy resume"
    requirement: PROP-05
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-vlc/tests/properties.rs (mapping, clamp, fixed keys, wrong kind, refused write)"
        status: pass
      - kind: integration
        ref: "crates/sucrose-engine-vlc/tests/player.rs#the_property_sets_picture_and_speed_survive_a_rebuilt_media_and_a_new_source (ignored, real libVLC): brightness 1.5, hue -90 and speed 2 after the rebuild"
        status: pass
    human_judgment: false
  - id: D3
    description: "A brightness change in the editor reaches the running libVLC video; the set volume gives the audio sessions the level 0.30"
    requirement: PROP-05
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/engines.rs#a_brightness_change_reaches_the_running_libvlc_video: engine started engine=\"Vlc\" on slots 0 and 1, property applied key=brightness, copy Properties/tone-videoVlcPlayer holds value 20, audio level applied sessions=1 level=0.30"
        status: pass
    human_judgment: true
    rationale: "That the picture visibly changes is the 04-81 E2 backstop; this run proves the call and the stored value, not the pixels"
  - id: D4
    description: "The library card offers Customize for a Gif or Video theme whose engine in effect is libVLC"
    requirement: PROP-05
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/library/card.rs#customize_for_a_gif_or_video_theme_follows_the_engine_in_effect and customize_follows_a_fallback_that_plays_libvlc_instead_of_the_configured_engine"
        status: pass
    human_judgment: false
---

# Phase 4 Plan 75: The VLC property set Summary

**A libVLC wallpaper has the legacy VLC property set with the D-06 volume after mute, edited live from Customize: the picture controls go through libVLC's adjust filter with the legacy mapping, speed to the rate, and volume and mute ride the audio sessions through the existing audio controller.**

## Performance

- **Duration:** 20 min
- **Started:** 2026-11-30T16:01:50Z
- **Completed:** 2026-11-30T16:21:00Z
- **Tasks:** 2 (Task 1 the tracer)
- **Files modified:** 17 (3 created)

## Accomplishments

- Tracer: the editor opens a libVLC theme as `VlcPlayer`, a `brightness` change is saved in `Properties/tone-videoVlcPlayer` and the renderer logs `property applied key=brightness`; a `volume` of 30 gives the sessions `audio level applied sessions=1 level=0.30`. The ignored desktop test passed on DISPLAY1 plus DISPLAY9 (both renderers `engine started engine="Vlc"`), 1.8 s.
- Pure rules in `sucrose_engine_vlc::properties`: legacy `MapWithPivot` in single precision (gamma's end is 0.00999999, as in C#), fixed ASCII keys only, wrong-kind controls and labels set nothing, values clamped and never logged (T-04-161).
- Real libVLC test (dummy outputs): brightness 1.5, hue -90 and speed 2 hold after a loop rebuild, a Heavy pause and resume (speed set while released applies on the resume) and a new source. libVLC keeps the adjust values by itself; only the speed is stored in the player.
- Customize: `customizable` counts `VlcPlayerLive`, including a fallback that plays libVLC; the display dialog follows.
- `cargo xtask ci` passed (fmt, clippy -D warnings, tests).
- Not run here: `cargo xtask audio-probe` for the 0.30 level (the log line is the same call the probe read in 04-74) and a look at the picture; both are 04-81 work (E2 backstop).

## Task Commits

1. **Task 1: a brightness change reaches a running libVLC video** - `c75996b4` (feat)
2. **Task 2 RED: Customize for libVLC cards** - `87fbcc5e` (test)
3. **Task 2 GREEN** - `cd2a50f2` (feat)
4. **Task 2: FEATURES rows** - `8093d476` (docs)

**Plan metadata:** the docs commit that carries this SUMMARY, STATE.md and ROADMAP.md.

## Files Created/Modified

See the frontmatter; line endings: every touched file is LF in the working copy except `docs/FEATURES.md` (CRLF, no final newline), edited bytewise so it stayed that way. No CRLF restore was needed.

## Decisions Made

- The set's `volume` and `mute` are carried by the renderer's audio controller, not written into libVLC (its volume is the session level, 04-74/D-047). The controller now starts from the set's values (new `with_engine_set`), maps the legacy key `mute` to its `muted`, and hands every other key to the engine.
- No new D- id: D-20 (names) and D-06 (volume) are applied as they stand.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Files outside the plan's list had to change**
- **Found during:** Task 1 and Task 2
- **Issue:** the plan names the engine crate, the service properties and the card, but libVLC's volume and mute are the audio controller's (04-74), so `apps/sucrose/src/render.rs` and `apps/sucrose/src/render/audio.rs` had to change; the new test needs `open_properties` and `wait_for_copy` (private in portal.rs, which Round E does not edit), so they were added to `tests/common/mod.rs`; a display-dialog test (`apps/sucrose-portal/src/dialogs/display.rs`) asserted that libVLC has no set.
- **Fix:** as above; the dialog test now uses the OS video engine for the no-set case and expects the editor opened for libVLC and then closed and reopened for CEF.
- **Verification:** `cargo test -p sucrose-portal` (444 passed), `cargo test -p sucrose --bin sucrose audio`.
- **Committed in:** c75996b4, cd2a50f2

**2. [Rule 1 - Bug] The gamma end of the mapping test**
- **Found during:** Task 1 unit test
- **Issue:** the test expected exactly 0.01; the legacy single-precision arithmetic gives 0.00999999.
- **Fix:** the test compares within 1e-5 and says why.
- **Committed in:** c75996b4

---

**Total deviations:** 2 auto-fixed (1 blocking, 1 bug in a test)
**Impact on plan:** none on scope.

## Known Stubs

None.

## Issues Encountered

- A Use between two libVLC (or mpv) themes keeps the previous theme's property values and does not apply the new theme's set (`LoadSource` carries no properties); same gap on mpv since 04-50. Recorded in deferred-items.md for 04-81 or /gsd-verify-work.
- Legacy flag kept as a known limit: libVLC's gamma filter may show no effect.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 04-81 can check E2 (the picture change on screen) and mark PROP-05 with the other Round E requirements.

## Threat Flags

None. T-04-161 is mitigated in `properties.rs` (fixed keys, clamped values, no option string, no value in logs).

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-30*

## Self-Check: PASSED

Created files and the four task commits exist; acceptance criteria of both tasks pass (VlcPlayer in service/properties.rs, onlyVlc in properties-vlc.json, volume right after mute, VlcPlayerLive in customizable); `cargo xtask ci` exit 0.
