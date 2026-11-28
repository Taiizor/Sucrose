---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 50
subsystem: properties-mpv
tags: [properties, mpv, working-copy, volume, security, prop-02, prop-05]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-48: PropertiesHost, ApplyProperty, Engine::apply_property; 04-49: PropertiesKind, kind_for, source_for, Assignment.properties"
provides:
  - "crates/sucrose-engine-mpv properties module: builtin_set, mpv_commands, REFUSED_PROPERTIES, is_refused, effective_level, control_from_json, start_set, PropertyApplier, PropertySink, Applied, Refused"
  - "properties-mpv.json: the legacy MpvProperties set with the D-06 volume right after mute"
  - "MpvEngine::apply_property and the start apply (after the hardening options); set_volume now plays the wallpaper volume times the set's volume"
  - "service: PropertiesKind::MpvPlayer (suffix MpvPlayer) for Gif and Video themes on mpv; source is the theme's own file, else the built-in mpv set"
  - "Log lines: mpv properties applied, properties from working copy"
affects: [04-51, 04-52, 04-56, PROP-02, PROP-05]
requirements-completed: []
actuals:
  tokens: 16200
  tasks: 2
  commits: 3
plan_head_before: 81c6c8ab85e6e046ae4af9b18d9818d5082b587f
plan_head_after: 6d1958657e5094810ffd7e299d89446aabab3394
tech-stack:
  added: []
  patterns: ["the player is a PropertySink, so every apply rule is tested with a stub and no libmpv", "volume and mute of the set are levels the engine combines with the wallpaper volume, never raw writes"]
key-files:
  created:
    - crates/sucrose-engine-mpv/src/properties.rs
    - crates/sucrose-engine-mpv/src/properties-mpv.json
    - crates/sucrose-engine-mpv/tests/properties.rs
  modified:
    - crates/sucrose-engine-mpv/src/engine.rs
    - crates/sucrose-engine-mpv/src/player.rs
    - crates/sucrose-engine-mpv/src/lib.rs
    - crates/sucrose-engine-mpv/Cargo.toml
    - Cargo.lock
    - apps/sucrose/src/service/properties.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/tests/portal.rs
    - docs/FEATURES.md
key-decisions:
  - "A dropdown on mpv sets its index (the legacy SetPropertyLong(value)) when the chosen item's text is a number, else the lower-cased text; an index outside the list sets nothing (the legacy app would have sent an empty string)"
  - "Refusal is compared in lower case, without a list suffix (-append, -add, -pre, -set, -clr, -remove, -toggle) and without an options/ or file-local-options/ prefix, so a theme cannot get a refused option in through another spelling"
  - "aid and wid are engine-owned and refused like the file-writing names, so a set cannot turn the sound on for a follower of a Duplicate group (Phase 2 D-02)"
  - "The set's volume and mute are levels: the player gets volume = round(WallpaperVolume x set volume / 100), 0 while muted; mute is also written as yes or no (legacy)"
  - "A broken theme file or working copy never stops a wallpaper: one warning, then the next source (copy, theme file, built-in set)"
  - "PlayerError::Property carries the name as a String and Player::set_property takes any name (pub(crate)), because theme keys are raw mpv names"
status: complete
coverage:
  - id: D1
    description: "A brightness change reaches a running mpv video: the editor opens the built-in mpv set (kind MpvPlayer, volume after mute), ChangeProperty brightness 20 is saved in Properties/video-clipMpvPlayer and the renderer logs property applied with no refusal"
    requirement: PROP-02
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs a_brightness_change_reaches_the_running_mpv_video (ignored test, run for this plan with a real clip from the library: ok; the renderer logged mpv properties applied controls=13 written=16 failed=0 refused=0, then property applied key=brightness)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The mpv built-in set is the legacy set with the D-06 volume right after mute, applied with the legacy rules and bounds"
    requirement: PROP-05
    verification:
      - kind: unit
        ref: "crates/sucrose-engine-mpv/tests/properties.rs (19 tests: set order, every control type, scale-blur, bounds, name passed as written, start_set sources, empty set)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Properties that write files, load code or open a channel are refused at start and live"
    requirement: PROP-05
    verification:
      - kind: unit
        ref: "tests/properties.rs every_name_that_writes_files_loads_code_or_opens_a_channel_is_refused, a_refused_name_stays_refused_with_another_case_a_list_suffix_or_an_options_path, a_refused_name_is_never_written_and_is_reported"
        status: pass
    human_judgment: false
  - id: D4
    description: "mpv plays at the wallpaper volume times the set's volume and mute mutes; a follower stays silent"
    requirement: PROP-05
    verification:
      - kind: unit
        ref: "tests/properties.rs the_effective_level_is_the_wallpaper_volume_times_the_sets_volume_and_mute_mutes, the_sets_volume_combines_with_the_wallpaper_volume_and_follows_a_new_global_level, mute_mutes_and_unmuting_brings_the_level_back"
        status: pass
      - kind: other
        ref: "follower silence is by construction (aid is engine-owned and refused for a set; set_audio(false) is the only writer); not measured with two real renderers in this plan"
        status: unknown
    human_judgment: true
    rationale: "Hearing the combined level on a real master and a silent follower is for the final Round C checkpoint 04-56"
duration: ~15 min
completed: 2026-11-28
---

# Phase 4 Plan 50: The mpv property set Summary

**mpv wallpapers have the legacy MpvProperties set with a D-06 volume after mute, applied with the legacy rules at the start and on every live change, and any property that writes files, loads code or opens a channel is refused.**

## Performance

- **Duration:** about 15 min
- **Tasks:** 2 (3 commits: the RED test commit, the implementation, the FEATURES rows)
- **Files modified:** 12 (3 created)

## Accomplishments

- `properties-mpv.json` is the legacy base64 set decoded verbatim with `volume` (0 to 100, step 1, 100, `Property.Localization.Volume` and its help, with an English `PropertyLocalization` table as Round B did) right after `mute`.
- `mpv_commands` implements the legacy rules; `PropertyApplier` holds the wallpaper volume, the set's volume and mute and writes `volume` as the combined level, so `MpvEngine::set_volume` (the settings volume, a master change) no longer overwrites the set's volume.
- `REFUSED_PROPERTIES` (36 names) plus the engine-owned `aid` and `wid`, matched case-insensitively with list suffixes and `options/` paths stripped; one warning per refusal, nothing set, at start and live.
- `start_set`: working copy, else the theme's own file (it overrides the built-in set), else the built-in set; an unreadable file is warned about once and the next source plays.
- Service: `PropertiesKind::MpvPlayer` for Gif and Video on mpv; the editor now opens a Video theme's properties.
- TDD: RED commit `b520f1b6` (stub returning nothing, 16 of 19 tests failed on their assertions), GREEN `0dbae4c7`.

## Task Commits

1. **Task 1 (tracer): a brightness change reaches a running mpv video** - `b520f1b6` (test, RED), `0dbae4c7` (feat, GREEN)
2. **Task 2: the mpv rows in FEATURES** - `6d195865` (docs)

**Plan metadata:** the commit of this SUMMARY with STATE.md and ROADMAP.md.

## Files Created/Modified

See the front matter. Line endings: `cargo fmt` rewrote `engine.rs` and `player.rs` of sucrose-engine-mpv to LF; CRLF was restored with `sed 's/\r\?$/\r/'` before the commit. `docs/FEATURES.md` was rewritten to LF by the edit helper and restored to CRLF with no final newline (checked: `w/crlf`, last line without newline). The service files, `apps/sucrose/tests/portal.rs` and the new files are LF and were left alone; `lib.rs` and `Cargo.toml` of the crate kept CRLF.

## Decisions Made

See `key-decisions`; none reopens an Accepted entry of docs/DECISIONS.md.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] libmpv was not next to the development executable**
- **Found during:** Task 1 (the ignored test printed its skip message)
- **Fix:** `cargo xtask fetch-engines --engine libmpv` (the pinned archive was cached and hash-verified, no download) placed `target/debug/libmpv-2.dll`; the test then ran and passed.
- **Files modified:** none tracked (`target/`)

**2. [Rule 2 - Missing critical] Engine-owned properties and spelling variants**
- **Found during:** Task 1 (threat T-04-110)
- **Issue:** a theme could turn the sound on for a silent follower with `aid`, and a refused option reaches mpv again as `scripts-append` or `options/input-ipc-server`.
- **Fix:** `aid` and `wid` are refused; the comparison strips list suffixes and option paths and ignores case. Tested.
- **Committed in:** `0dbae4c7`

**3. [Rule 3 - Blocking] A new direct dependency on serde_json in sucrose-engine-mpv**
- A workspace dependency already used by other crates (no new crate in Cargo.lock beyond the edge); needed to read a live control's JSON text.

---

**Total deviations:** 3 auto-fixed (1 missing critical, 2 blocking).
**Impact on plan:** none on the architecture; the file list grew by `Cargo.toml` and `Cargo.lock`.

## Issues Encountered

- `cargo xtask ci` passed (exit 0, 58 test result lines ok, no flaky test failed, none rerun).
- The scratch data folder of the integration test imported the maintainer's C# `Cache\Properties` (D-20, read-only copy into `target/tmp`); nothing was written outside `target/`. `tasklist.exe` showed no Rust Sucrose process afterwards.
- Not measured here: two real renderers (a master and a silent follower) with a set volume; the unit tests cover the levels and `aid` is refused for sets.

## Known Stubs

None.

## Threat Flags

None: T-04-110 and T-04-111 are mitigated (refusal list, bounds) and tested; no new endpoint or file access beyond the working copy path the service already computes.

## User Setup Required

None.

## Next Phase Readiness

04-51 adds the Sucrose mute and volume set for URL wallpapers and Web themes without a file; the mpv set is ready for the editor and the final Round C checkpoint 04-56 (PROP-02 and PROP-05 are not marked here).

## Self-Check: PASSED

- Created files exist: properties.rs, properties-mpv.json, tests/properties.rs.
- Commits `b520f1b6`, `0dbae4c7`, `6d195865` are ancestors of HEAD; `git rev-list --count` of the plan range is 3.
- Acceptance criteria: `REFUSED_PROPERTIES` in properties.rs, `"volume"` in properties-mpv.json, `stream-record` in docs/FEATURES.md (CRLF kept), H:\Sucrose only read, no Rust Sucrose process left.
