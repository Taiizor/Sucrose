---
phase: 05-m4-product-features
plan: 45
subsystem: theme-create-video
tags: [theme-create, video, media-foundation, source-reader, generated-preview, measurement-drivers]

requires:
  - phase: 05-m4-product-features
    provides: "05-44: theme_preview (gif_preview, cover_jpeg, PreviewOutcome, Fallback), the Gif create path, copy_chunked, DEFAULT_SHELL_COVER, the cancel flag, the drop zone; 05-43: the Create Theme dialog"
provides:
  - "sucrose_engine_mf::frames::{grab_frames, FrameGrab, Frame, FrameError, frame_size, bgrx_row_to_rgba}: frames of a video through a Media Foundation source reader"
  - "theme_preview::video_preview: a looping 320 px GIF of about 3 s of the video, with the 1.5 MiB fallbacks"
  - "Video themes created through the service (s_<name> copy, shell cover, picked or generated preview) and the Video tile"
  - "Ignored drivers themes_measure_create_video and themes_measure_import_large for 05-54"
affects: [05-46, 05-52, 05-53, 05-54]

actuals:
  tokens: 30800
  tasks: 2
  commits: 2
plan_head_before: 0e4bdca278acbaef887b3ca8a736887b3545674f
plan_head_after: e88942a6547eeffd3a4d4e6de74e0e479fff2077

tech-stack:
  added: []
  patterns:
    - "A Media Foundation grab starts COM (multithreaded, left again unless the thread is single-threaded) and Media Foundation on the calling thread and shuts both down before it returns; every MF object drops first"
    - "A video preview that cannot be made (no Media Foundation, no codec, not a video, too large, too slow) is the default preview, never a failed create"

key-files:
  created:
    - crates/sucrose-engine-mf/src/frames.rs
    - crates/sucrose-engine-mf/tests/frames.rs
  modified:
    - crates/sucrose-engine-mf/src/lib.rs
    - apps/sucrose/src/theme_preview.rs
    - apps/sucrose/src/theme_ops.rs
    - apps/sucrose/tests/themes.rs
    - apps/sucrose/tests/common/mod.rs
    - apps/sucrose-portal/src/dialogs/create.rs
    - apps/sucrose-portal/src/assets.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md

key-decisions:
  - "Frames are asked from the reader as RGB32 at the final size (the advanced video processor converts and scales); a video it cannot scale gets the default preview, no software scale (the limit the maintainer accepted)"
  - "The GIF frame delay is 100 ms, or the video's own spacing when it has fewer than 10 frames per second, so a slow video is not sped up"
  - "The drivers wait for the theme worker's idle end (log theme worker stopped) after printing measure driver done, so a measurement running beside them sees the service rest"

requirements-completed: []

coverage:
  - id: D1
    description: "grab_frames reads 25 to 30 opaque frames 320 px wide from 1 s on, in time order, stops on cancel, errors for a text file and a missing file without naming a path"
    requirement: THEM-01
    verification:
      - kind: integration
        ref: "crates/sucrose-engine-mf/tests/frames.rs#grab_frames_reads_three_seconds_at_ten_frames_per_second, grab_frames_stops_when_cancelled, grab_frames_of_a_text_file_is_an_error"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-mf/src/frames.rs#frame_size_scales_down_and_never_up, rgb32_rows_become_opaque_rgba, a_grab_keeps_at_most_seconds_times_fps_frames"
        status: pass
    human_judgment: false
  - id: D2
    description: "video_preview encodes a looping 320 px GIF with 100 ms frames, again at lower rates under a cap, then the default; a broken file falls back; a cancel writes nothing"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "apps/sucrose/src/theme_preview.rs#video_preview_stays_under_the_cap_or_falls_back, video_preview_keeps_the_spacing_of_a_slow_video, video_preview_of_a_broken_file_falls_back_to_the_default, video_preview_stops_when_cancelled"
        status: pass
    human_judgment: false
  - id: D3
    description: "A Video theme is created through the service with s_<name>, the shell or default cover and a generated preview that is not the default"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "apps/sucrose/src/theme_ops.rs#theme_ops_create_video_copies_the_source_and_falls_back_for_a_file_that_is_no_video, theme_ops_create_video_stopped_before_it_begins_makes_nothing"
        status: pass
      - kind: integration
        ref: "apps/sucrose/tests/themes.rs#themes_create_a_video_theme_through_the_service"
        status: pass
    human_judgment: false
  - id: D4
    description: "The Video tile follows Gif and Url, its drop zone and preview note read the legacy and new texts, a Gif is refused as a video source, Create sends the file"
    requirement: THEM-01
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/dialogs/create.rs#create_video_tile_follows_gif_and_url_and_reads_its_note, create_step_one_lists_the_url_and_youtube_tiles_in_the_legacy_order, rtl_create_mirrors_tiles_back_counters_and_footer"
        status: pass
    human_judgment: true
    rationale: "A GPUI view test proves bounds, texts and behaviour; how two rows of tiles look was not captured (05-54 and the maintainer's verification own it)"
  - id: D5
    description: "The preview numbers (3 s from 20 %, 10 fps, 320 px, 1.5 MiB, 20 s) on the maintainer's own videos and codecs"
    verification: []
    human_judgment: true
    rationale: "Assumed numbers (05-RESEARCH A20), measured in 05-54 on the release build; this plan used only the 5 s tone fixture"
  - id: D6
    description: "The two measurement drivers run and print measure driver done"
    requirement: THEM-01
    verification:
      - kind: other
        ref: "cargo test -p sucrose --test themes themes_measure_create_video / themes_measure_import_large -- --ignored (debug build, once each)"
        status: pass
    human_judgment: false

duration: 22min
completed: 2026-12-09
status: complete
---

# Phase 5 Plan 45: Video themes with a preview made from the video Summary

**A Video theme is created through the service with its source copied as s_<name>, the shell's thumbnail as cover and a looping 320 px GIF of about 3 s of the video as preview, grabbed by a Media Foundation source reader in sucrose-engine-mf (no external tool); every failure keeps the theme and uses the default preview.**

## Performance

- **Duration:** about 22 min
- **Started:** 2026-12-09T00:04:56Z
- **Completed:** 2026-12-09T00:27:00Z
- **Tasks:** 2
- **Files modified:** 13 (2 new)

## Accomplishments

- **05-RESEARCH open question 11 answered:** the media engine has no seek-and-read call, so frames.rs uses MFCreateSourceReaderFromURL with advanced video processing, asks for RGB32 at the final size, seeks to 20 % (0 when the duration is unknown or the source cannot seek), keeps one frame per 1/10 s for 3 s (at most 30), and stops on the cancel flag, at the end of the stream or after 20 s. The buffer is read through IMF2DBuffer (negative pitch honoured) or, without it, the default stride. On the tone fixture (480 x 270, 5 s): 30 frames of 320 x 180 from 1 s, a 135 KB preview in about 0.6 s (debug build). The picture is right side up: it was compared with the shell's own thumbnail of the same file.
- theme_preview::video_preview: looping GIF, 100 ms frames; above 1.5 MiB it is made again at 8 and 5 frames per second, then with encoder speed 30, then the default preview. The grab gets what is left of the 20 s limit.
- The Video create path: thirteen extensions in any case, the cover order and the preview order as for Gif, Locked and Access, Stop Creating honoured in the copy, the grab and the encoding. Log line "theme preview kind=video bytes= frames= fps=".
- The Video tile (icon Video, added to PageIcons) after Gif and Url, the 05-44 drop zone with the Video extensions, and the note Portal.ThemeCreate.PreviewNote.Video. Four tiles do not fit one row of the 640 px dialog, so YouTube starts the second row (the tile tests say so).
- Two ignored drivers for 05-54 (own data folder under target/measure-drivers, telemetry and Library Start off): the create of a Video theme from the tone fixture and the import of a generated 300 MB archive of random bytes (about 314 MB zip). Each ran once in a debug build: create 638 ms, import 488 ms, both printing "measure driver done" and then "measure driver rested" after "theme worker stopped".

## Task Commits

1. **Task 1: Video theme with a preview from the video (tracer)** - c8338f21 (feat)
2. **Task 2: drivers, FEATURES, ARCHITECTURE** - e88942a6 (feat)

**Plan metadata:** the docs commit that follows this file.

## Decisions Made

See key-decisions. No entry in docs/DECISIONS.md (D-26 covers it; D-060 stays the last id, D-061 stays reserved for 05-51).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] TestService::start_at added to tests/common/mod.rs**
- **Found during:** Task 2
- **Issue:** the drivers must keep their data under target/measure-drivers (the plan's verify greps it); TestService only started under the target tmp folder.
- **Fix:** a small start_at(dir, overrides); start_filtered now shares start_in with it. The file is not in the plan's files_modified.
- **Commit:** e88942a6

**2. [Rule 1 - Bug] An existing test case for an unsupported type used Video**
- **Found during:** Task 1. theme_ops_create_refuses_invalid_fields_and_writes_nothing used WallpaperType::Video as the type with no create path; it now uses Web (still unsupported until 05-46).
- **Commit:** c8338f21

### Scope notes

- Frame has an at_ms field and FrameGrab a limit field beyond the plan's lists: the test of "the first frame not before 1 s" needs the time of a frame, and the 20 s limit has to be a number the preview can shorten.
- PreviewOutcome has a new variant Video { bytes, frames, fps } and Fallback the variants NotVideo and Unsupported.
- The strings (the Video note in sucrose.en.yml and REQUIRED_KEYS) were committed with Task 1, not Task 2; the keys are covered by the existing Portal.ThemeCreate. entry of AWAITING_TRANSLATION.
- The frame delay is 100 ms except for a video below 10 frames per second, whose own spacing is kept (the plan says 100 ms frames; a 5 fps video would otherwise play twice as fast).

**Total deviations:** 2 auto-fixed (1 blocking, 1 bug), 4 scope notes. **Impact:** none on the plan's truths.

## Issues Encountered

None that remain. Clippy asked for as_chunks in three places (the workspace's chunks_exact_to_as_chunks), fixed.

## What was run and what was only read

Run: cargo xtask ci (fmt, clippy -D warnings, workspace tests), exit 0, 3549 passed, 0 failed (3535 before this plan). The frames test binary 20 times, "cargo test -p sucrose --bin sucrose video" (11 tests, among them the video_preview and theme_ops_create_video ones) 20 times and "themes create_a_video" against a real service 20 times: 0 failures in all 60. Task 1 and Task 2 verify pieces one by one (frames 3, video_preview 4, themes create_a_video, Portal create tests 21, create_every_text_resolves, both drivers, clippy of the three crates). The tone fixture was made by cargo xtask synth-library --media-fixtures under target/preview-fixtures; the drivers' data is under target/measure-drivers (about 620 MB, untracked, inside target/). The picture check read PNGs I made from the generated GIF and from the theme's own Thumbnail.jpg (files only; no screen was captured, no window opened, no input sent); no Sucrose process was started outside the tests and tasklist shows none. The macOS and Linux arms (the Unsupported grab, its unit test) were not compiled here (CI). Not run: a video from any real library, other codecs than the fixture's, a video the video processor cannot scale, a release-build measurement (05-54), the 24 other languages (05-52, 05-53), a capture of the two-row tile layout, the GitHub CI.

## Names later plans rely on

New public names: sucrose_engine_mf::frames::{grab_frames, FrameGrab (PREVIEW, max_frames), Frame, FrameError, frame_size, bgrx_row_to_rgba}; theme_preview::{video_preview, PreviewOutcome::Video, Fallback::{NotVideo, Unsupported}}; in theme_ops: VIDEO_EXTENSIONS, generated_preview_of(kind, staging, name, cancel) (replaces gif_preview_of), the create gate now accepts Video; TestService::start_at (tests/common). Portal: TILES has four entries (Gif, Url, Video, YouTube; 05-46 adds Web between Url and Video), VIDEO_EXTENSIONS, source_extensions(Video), selector create-tile-Video. Keys: Portal.ThemeCreate.PreviewNote.Video (new), legacy Portal.ThemeCreate.{Video, Video.Description, DragDrop.Video, DragDrop.Video.Title} joined REQUIRED_KEYS. Log lines: "theme preview kind=video bytes= frames= fps=", "theme preview kind=video reason=... theme preview is the default", driver lines "measure driver done <what>" and "measure driver rested". Tests: the three frames tests, frame_size_scales_down_and_never_up, rgb32_rows_become_opaque_rgba, a_grab_keeps_at_most_seconds_times_fps_frames, the four video_preview_* tests, theme_ops_create_video_* (two), themes_create_a_video_theme_through_the_service, create_video_tile_follows_gif_and_url_and_reads_its_note, ignored themes_measure_create_video and themes_measure_import_large. Renamed: none; the 05-44 step-one test keeps its name and now expects four tiles on two rows, and the RTL test compares Url with Video (the same row) instead of YouTube.

## Known Stubs

None.

## Threat Flags

None. T-05-96 is mitigated and tested: at most 30 frames of 320 px, a 20 s limit, the cancel flag, only Media Foundation's own decoders, and the default preview on any error.

## Next Phase Readiness

- 05-46 can add Web between Url and Video in TILES and Web, Application to the create gate.
- Open for 05-54: the measured numbers of the drivers on the release build, real videos of the maintainer's kinds (codecs, sizes), the look of the two-row tile layout and the drop zone.

## Self-Check: PASSED

- frames.rs and tests/frames.rs exist; commits c8338f21 and e88942a6 are on this branch (git rev-list --count from the recorded base gives 2); touched text files show i/lf w/lf; every unsafe block in frames.rs has a // SAFETY: line (clippy's undocumented_unsafe_blocks passes); the generated Preview.gif differs from the default.
