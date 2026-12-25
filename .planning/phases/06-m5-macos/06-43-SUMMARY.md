---
phase: 06-m5-macos
plan: 43
subsystem: infra
tags: [macos, avfoundation, engine-fallback, codec, webm, vp9, portal, ipc, toast, volume]

# Dependency graph
requires:
  - phase: 06-m5-macos
    provides: "06-42: the crate sucrose-engine-avf with refusal(); 06-40: the five English codec and built-in texts and the os parameter of the Portal's page functions; 06-41: the system version the report gives the OS web view"
provides:
  - "NebulaLive plays with AVFoundation on macOS; the report says Installed with the macOS version"
  - "A file it cannot decode plays with the next engine of the video order for that run, cause Codec"
  - "Portal protocol 20: FallbackView carries its cause; the codec toast, the Video Player status line and codec note"
  - "VolumeAt::Engine: where there is no volume per process, the player's own volume carries the level"
  - "D-085"
affects: [06-44, 06-45, 06-46, 06-49, 06-50, 06-51]

# Actuals (chars/4 over the realized diff of the four task commits)
actuals:
  tokens: 11200
  tasks: 2
  commits: 4
commits: 4
plan_head_before: d4a390c3419317fa17d0192a691c798023c14f2d
plan_head_after: b7596649745798da7f6f3bd738c17c062e15849e

tech-stack:
  added: []
  patterns:
    - "A fallback names its cause; only an Unavailable one says that an engine is not available"
    - "The note of a wallpaper type is taken from all jobs (Fleet::refresh_fallbacks), not from the last one"

key-files:
  created: []
  modified:
    - Cargo.toml
    - Cargo.lock
    - apps/sucrose/Cargo.toml
    - apps/sucrose/src/engines.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/src/render/audio.rs
    - apps/sucrose/tests/portal.rs
    - crates/sucrose-ipc/src/portal.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/toast.rs
    - apps/sucrose-portal/src/settings/wallpaper.rs
    - apps/sucrose-portal/src/dialogs/display.rs
    - apps/sucrose-portal/src/library/card.rs
    - docs/DECISIONS.md

key-decisions:
  - "D-085: the built-in video player of macOS is AVFoundation; a file it cannot decode plays with the next engine (D-048 amended by a dated line)"
  - "VideoToolbox is asked about AV1 only for an AV1 file, so no other video makes the service load it"
  - "The Video Player row of macOS shows the built-in status line while Built-in is chosen and ready, so that text is seen"

requirements-completed: []

coverage:
  - id: D1
    description: "A refused file is played by mpv, libVLC or a web engine for this run; the setting stays and a playable file uses the built-in player again"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/engines.rs#a_webm_set_to_the_built_in_player_plays_with_mpv_for_this_run"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/engines.rs#a_refused_file_never_stands_in_with_the_built_in_player"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/engines.rs#the_built_in_players_refusal_is_read_from_the_files_bytes"
        status: pass
    human_judgment: false
  - id: D2
    description: "The note of a type stays while any monitor's wallpaper of that type has one, and a codec fallback keeps the playing tooltip"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/service.rs#the_note_of_a_type_stays_while_any_of_its_wallpapers_has_one"
        status: pass
      - kind: unit
        ref: "apps/sucrose/src/service.rs#a_codec_fallback_leaves_the_tooltip_of_the_playing_theme"
        status: pass
    human_judgment: false
  - id: D3
    description: "Wallpaper volume, mute, follower and the sound rules reach the player as its own volume where there is no volume per process"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "apps/sucrose/src/render/audio.rs#an_engine_that_carries_its_volume_is_told_what_the_person_hears"
        status: pass
    human_judgment: false
  - id: D4
    description: "The Portal says why: cause on the wire, codec toast with Use mpv for Videos only where mpv plays, no engine alert, status line and codec note on macOS"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "crates/sucrose-ipc/src/portal.rs#the_portal_protocol_version_is_20_because_a_fallback_names_its_cause"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/app.rs#a_codec_fallback_raises_the_codec_toast_with_its_mpv_button"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/toast.rs#the_codec_toast_offers_mpv_only_when_mpv_plays"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/wallpaper.rs#wallpaper_a_codec_fallback_is_no_missing_engine"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/wallpaper.rs#wallpaper_the_built_in_player_of_macos_names_its_codecs"
        status: pass
    human_judgment: true
    rationale: "Drawn in GPUI's test window only; the toast and the row are first photographed on a Mac at push 4"
  - id: D5
    description: "The built-in player plays on a Mac through the service"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "apps/sucrose/tests/portal.rs#the_engine_report_follows_the_welcome_and_comes_again_on_request on a macOS runner, and 06-46's engine test"
        status: unknown
    human_judgment: true
    rationale: "macOS code was only type-checked and linted here"
  - id: D6
    description: "Which H.264 and HEVC profiles AVFoundation of macOS 14.2 plays"
    verification: []
    human_judgment: true
    rationale: "Backstop truth of the plan: a real Mac"

duration: 22min
completed: 2026-12-25
status: complete
---

# Phase 6 Plan 43: The built-in video player of macOS in the service and the Portal Summary

**NebulaLive now starts AVFoundation on macOS; a video it cannot decode, read from the file's bytes, plays with the next engine for that run, and the Portal says that the file is the reason and offers mpv (Portal protocol 20).**

## Performance

- **Duration:** about 22 min
- **Started:** 2026-12-25T09:20:41Z
- **Completed:** 2026-12-25T09:42:33Z
- **Tasks:** 2
- **Files modified:** 15

## Accomplishments

- `engines::pick` takes the source's refusal; a refusing built-in player counts as unavailable for that choice (`FallbackCause::Codec`), and the file is read only when the choice comes to that player.
- The renderer starts `sucrose_engine_avf` for `BuiltInVideo` where it is built; the report gives it the macOS version.
- `Fleet::refresh_fallbacks` keeps a type's note while any job of the type has one.
- The Portal shows the codec toast, the Video Player status line and codec note on macOS, and no engine alert for a codec fallback.

## Task Commits

1. **Task 1: NebulaLive starts AVFoundation, and a WebM falls back by its bytes (tracer, tdd)** - `4ccff12b` (test), `5f52b204` (feat). The tracer gate reran Task 1's verify command after the commit: passed.
2. **Task 2: The Portal names the codec (tdd)** - `10ddc00e` (test), `b7596649` (feat)

TDD: the new tests of both `test` commits failed on their assertions against compiling placeholders (the report test of tests/portal.rs passes on Windows before and after, as its Windows arm did not change). GSD's RED classifier has no libtest adapter, so this was judged from the output. No refactor commit.

## What was run and what was only read

Run, on Windows: both verify commands of the plan as written (they pass), `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p sucrose --bins` (1327 passed, 2 ignored), `cargo test -p sucrose --test portal` (60 passed, 45 ignored), `cargo test -p sucrose-portal` (1000 passed), `cargo test -p sucrose-ipc`. Run, in the Linux container (rustc 1.100.1): workspace clippy natively, and clippy of `-p sucrose --all-targets` for `aarch64-apple-darwin` and `x86_64-apple-darwin` with the stand-in C compiler. Cargo.lock stays at 982 packages; 16 keys stay awaited.

Not run: anything on macOS; no Sucrose app was started on this machine outside the test processes. The whole workspace test run is the orchestrator's gate.

## Decisions Made

D-085, with a dated line under D-048.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] The built-in status line is drawn in the Video Player row**
- **Found during:** Task 2
- **Issue:** the plan asks `status_line` of NebulaLive to use `BuiltIn.Ready`, but `status_line` is drawn only for the two web engine rows, so the text would never be seen. 06-UI-SPEC lists a Built-in status line among the engine rows.
- **Fix:** on macOS, while Built-in is the Video Player and ready, the row shows that status line (with the version) above the codec note. Windows and Linux draw nothing new.
- **Files modified:** apps/sucrose-portal/src/settings/wallpaper.rs
- **Committed in:** `b7596649`

### Smaller differences

- Root `Cargo.toml` got the workspace entry for `sucrose-engine-avf` (06-42 left it to this plan); it is not in `files_modified`.
- Two tests beyond the plan's list: the refusal helper on real bytes, and the codec toast through the Portal with a press on its mpv button. For the press, a warning toast's buttons carry the debug selector `toast-action-{index}`.
- The view test of the codec note sits in the module `desktop_tests`, where the page helpers are.

---

**Total deviations:** 1 auto-fixed (missing critical) and the smaller differences.
**Impact on plan:** no scope added beyond the visible status line.

## Issues Encountered

- The first run of the report test alone, chained after the unit tests, ended with exit 1 and an empty log file; run again unchanged it passed, as did every later run. The cause is unknown.

## For the maintainer

- The codec toast and the row note name only WebM and VP9 (the texts of 06-40). The rule also refuses VP8, and AV1 on a Mac without an AV1 decoder; for those the sentence names the wrong codec, while the log line names the right one. A change needs new text in 25 languages; no key was added here.
- "Use mpv for Videos" is drawn as the other toast buttons are (ghost); 06-UI-SPEC calls it primary, and the toast layout has no primary button.

## Known Stubs

None.

## Names later plans rely on

- `engines::FallbackCause { Unavailable, Codec }`, `FallbackNote::cause`, `engines::pick(report, kind, configured, refusal)`, `engines::built_in_refusal(built, source, av1)`
- `Fleet::refresh_fallbacks`; `VolumeAt::Engine`
- `sucrose_ipc::portal::FallbackCauseView`, `FallbackView::cause`, `PORTAL_PROTOCOL_VERSION` 20
- `toast::offers_mpv`; selectors `wallpaper-codec-note`, `toast-action-{index}`
- The fallback reason of a refused file: `the file is WebM|VP8|VP9|AV1 and macOS's own player does not decode it`
- Tests: `a_webm_set_to_the_built_in_player_plays_with_mpv_for_this_run`, `wallpaper_the_built_in_player_of_macos_names_its_codecs`, `a_codec_fallback_raises_the_codec_toast_with_its_mpv_button`, `the_portal_protocol_version_is_20_because_a_fallback_names_its_cause`

## User Setup Required

None - no external service configuration required.

## Next

Not proven until a macOS runner (push 4, 06-46):

- the report test's macOS arm (`the_engine_report_follows_the_welcome_and_comes_again_on_request`: Ready with a version);
- the renderer playing through `sucrose_engine_avf` from the service (06-46's engine test), with the volume and mute as the player's own, and no sound from a follower at its start (the player opens at the job's volume and the mute is queued right after);
- a WebM set to Built-in falling back on a Mac, and the codec toast and row in a window capture.

For 06-46: the sentences of docs/FEATURES.md (rows Video and "Engine names and fallback") and of docs/MEASUREMENTS.md follow from the recorded run.

MAC-02 stays out of `requirements-completed`: only 06-51 decides it.

## Self-Check: PASSED

The four task commits are ancestors of HEAD and every test named above exists.
