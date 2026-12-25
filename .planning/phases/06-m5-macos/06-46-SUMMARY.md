---
phase: 06-m5-macos
plan: 46
subsystem: testing
tags: [macos, ci, libvlc, avfoundation, gif, mpv, core-animation, retina, span, sucrose-app]

requires:
  - phase: 06-m5-macos
    provides: "06-42 and 06-43: the built-in video player of macOS and its codec fallback; 06-44: libVLC on macOS; 06-45: the built-in GIF renderer on macOS; 06-37 and 06-41: macos_engines.rs and its helpers"
provides:
  - "Service and Sucrose.app tests of libVLC, mpv, the built-in player and the built-in GIF renderer on the three hosted Macs"
  - "rust.yml step \"macOS player tests (Round C)\" with a virtual 2x display and every line required"
  - "Fixes of product faults the tests and runs found (libVLC GIF, unreadable libVLC, AVFoundation last frame, close answer, repeats, YouTube properties in WKWebView)"
  - "docs: FEATURES, ARCHITECTURE, MEASUREMENTS of run 51815984029; 06-REAL-MAC RM-82..RM-90"
affects: [06-47, 06-48, 06-51]

actuals:
  tokens: 70000
  tasks: 2
  commits: 22
plan_head_before: 786027669b9882f3fcb3adf6026cad509a708ef2
plan_head_after: 96e257518e41ac93f4a8aa1f5cb4f0220f0a255d
commits: 22

tech-stack:
  added: []
  patterns:
    - "A service test can start its service with variables and keep its standard error (common::Extras); its renderers inherit both"
    - "libVLC on a hosted Mac: a library of test code asks for Apple's software renderer, inserted with DYLD_INSERT_LIBRARIES; every line says which renderer drew"
    - "Sharpness of a video engine on a 2x display: a GIF of one-pixel stripes must stay black and white in the screenshot"

key-files:
  created:
    - crates/sucrose-engine-vlc/tests/fixtures/short.gif
  modified:
    - apps/sucrose/tests/macos_engines.rs
    - apps/sucrose/tests/common/macos.rs
    - apps/sucrose/tests/common/mod.rs
    - .github/workflows/rust.yml
    - crates/sucrose-engine-vlc/src/player.rs
    - crates/sucrose-engine-vlc/src/options.rs
    - crates/sucrose-engine-vlc/src/loader.rs
    - crates/sucrose-engine-avf/src/player.rs
    - crates/sucrose-engine-avf/src/player/macos.rs
    - apps/sucrose/src/service.rs
    - crates/sucrose-engine-web/src/pages/YouTubeContent.html
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
    - docs/MEASUREMENTS.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md
    - .planning/phases/06-m5-macos/deferred-items.md

key-decisions:
  - "A GIF gets :no-avcodec-dr on every OS (maintainer, 2026-12-25): a difference from the C# app, whose options have the fault"
  - "libVLC and mpv pictures are checked within 40 per channel, the others within 24: libVLC with the software renderer showed pure blue 23 off"
  - "Pictures of libVLC on the hosted Macs are claimed only as those of the inserted software renderer"

requirements-completed: []

coverage:
  - id: D1
    description: "libVLC plays a GIF and a Video theme through the service and Sucrose.app on the hosted Macs, drawn by the inserted software renderer"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "run 51815984029: libvlc_is_reported_ready_and_plays_gif_and_video, the_app_plays_with_libvlc_and_the_built_in_player (three macOS images)"
        status: pass
    human_judgment: true
    rationale: "No image has accelerated OpenGL: whether libVLC draws on a real Mac is RM-68"
  - id: D2
    description: "mpv, the built-in player and the built-in GIF renderer (XavierLive and VexanaLive) play through the service with checked, moving pictures"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "run 51815984029: mpv_plays_gif_and_video, the_built_in_player_plays_a_video_and_hands_a_webm_to_mpv, the_built_in_gif_renderer_plays_under_both_legacy_names"
        status: pass
    human_judgment: false
  - id: D3
    description: "A WebM set to the built-in player plays with mpv for that run and the Portal's toast names the codec"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "run 51815984029: the_built_in_player_plays_a_video_and_hands_a_webm_to_mpv, the_app_says_why_a_webm_plays_with_mpv; portal-codec-toast.png of the three images"
        status: pass
    human_judgment: true
    rationale: "The maintainer looks at the pictures at the end of the round (V5, D-01)"
  - id: D4
    description: "A damaged libVLC (no core, empty plugins, no read permission) is reported missing, the theme plays with mpv and nothing crashes"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "run 51815984029: a_damaged_libvlc_falls_back_and_says_why"
        status: pass
      - kind: unit
        ref: "crates/sucrose-engine-vlc/src/loader.rs#a_library_or_core_without_the_read_permission_is_not_there"
        status: pass
    human_judgment: false
  - id: D5
    description: "Each engine shows its part of a Span; libVLC and the GIF renderer draw one pixel per pixel on the virtual 2x display"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "run 51815984029: the_video_engines_draw_sharp_on_a_2x_display_and_their_part_of_a_span (macos-latest, macos-15-intel)"
        status: pass
    human_judgment: false
  - id: D6
    description: "The crate tests of the three engines run on every macOS leg with every line they have to print"
    requirement: "MAC-02"
    verification:
      - kind: integration
        ref: "run 51815984029: step \"macOS player tests (Round C)\" on the three images"
        status: pass
    human_judgment: false
  - id: D7
    description: "Hardware decoding, audible sound, sleep with a playing video, an unplugged audio device, ProMotion, Rosetta"
    verification: []
    human_judgment: true
    rationale: "Real Mac only: 06-REAL-MAC RM-82..RM-90"

duration: 5h 23m
completed: 2026-12-25
status: complete
---

# Phase 06 Plan 46: The GIF and Video engines on the hosted Macs Summary

**libVLC, mpv, the built-in AVFoundation player and the built-in GIF renderer play through the service and Sucrose.app on the three hosted Macs (run 51815984029, all ten jobs green); libVLC does so only with Apple's software renderer inserted by test code, and a normal start on these images shows nothing.**

## Performance

- **Duration:** 5h 23m wall time, the three CI runs of push 4 and their fixes included
- **Started:** 2026-12-25T12:26:48Z
- **Completed:** 2026-12-25T17:49:49Z
- **Tasks:** 2
- **Commits:** 22 before this one, measured from 786027669b98

## Accomplishments

- Eight tests in `macos_engines.rs` (six in the engine step, two with `Sucrose.app`) and the step "macOS player tests (Round C)".
- Every GIF and Video engine of macOS has a recorded run with checked pictures, and the docs name it.
- Product faults found on the way are fixed (below and in "Post-execution review").
- FEATURES, ARCHITECTURE and MEASUREMENTS say what the run showed; 06-REAL-MAC has RM-82 to RM-90 and RM-68 names this plan.

## Task Commits

1. **Task 1 (tracer): the engines through the service, and the player step** - `37409a9f` (test), after the two fixes `ae8fe7b7` and `0cf64490`. The tracer gate ran the verify command again after the commit: exit 0.
2. **Task 2: push 4 and the docs** - the orchestrator pushed (D-53); fixes listed under "Post-execution review"; docs `96e25751`.

## Push 4 (Round C)

| Run | Commit | Result |
|---|---|---|
| 51793481297 | 833858d4 | red on the three Macs |
| 51807564604 | 92a20b73 | red on macos-latest and macos-15-intel, macos-26-intel green |
| 51815984029 (counting) | 6d298542 | all ten jobs green |

Jobs of the counting run (minutes): fmt 0.6, deny 1.5, windows-latest x86_64 9.7, windows-latest i686 12.0, windows-11-arm 12.5, ubuntu-latest 3.7, ubuntu-24.04-arm 4.5, macos-latest 61.0, macos-15-intel 62.3, macos-26-intel 54.7. Both allowed repeats were used.

Record: `target/vlog/06-46-ci.txt` (not committed; a copy per run id). Its job minutes are whole numbers, the form the plan's check reads. The plan's Task 2 check ran on it and on the committed docs: exit 0.

Lines of the counting run, in short:

- `macos engine tests (Round C)`: macos-latest and macos-15-intel "19 passed, 0 not tested on this leg, 2 real Mac only, of 21"; macos-26-intel "14 passed, 5 not tested on this leg, 2 real Mac only, of 21".
- Every `macos_player: …`, `vlc_player: …` and `macos_present: … checks passed` line on the three images; `macos_present: fit checks passed, the 2x part ran`.
- `vlc_player: the pictures were drawn by Apple's software renderer, asked for by the library this test inserts`.
- `vlc_player: as this Mac is, a start failure after 12844 / 15152 / 15451 ms: libVLC opened no video output within 8 s`.
- `libvlc-sharp` and `built-in-gif-sharp`: "screenshot (3840, 2160) pixels of … at 2x, 1.000 of the neighbouring pixels differ".
- `macos engines measurement …` lines: the tables of docs/MEASUREMENTS.md.

Tests that did not run, with the reason:

- macos-26-intel (`engine_tests: short`): `cef_draws_sharp_on_a_2x_display_and_its_part_of_a_span`, `cef_runs_on_two_displays_with_one_persistent_profile`, `wkwebview_draws_sharp_on_a_2x_display_and_its_part_of_a_span`, `wkwebview_runs_on_two_displays_with_one_persistent_profile`, `the_video_engines_draw_sharp_on_a_2x_display_and_their_part_of_a_span`.
- All images: YouTube playback is real Mac only (`cef_plays_a_youtube_theme` error 150, `wkwebview_plays_a_youtube_theme` error 0, nothing of YouTube seen).

## Pictures looked at

I read a sample of the run's PNGs, mostly of macos-latest, some of both Intel images. They show: the tone video (red left, blue right, the white bar) on libVLC, mpv, the built-in player and in `Sucrose.app`; the four colours with the green or red block for the GIFs; the WebM on mpv; Span parts without black bars (those I opened); black where WKWebView's YouTube page is refused; and on the three images the codec toast "Built-in can't play this video." with "Use mpv for Videos". In the striped pictures the scaled-down view reads grey; the check reads the full-size pixels. Not every picture was opened; the maintainer's look (V5) is still due.

## What was run and what was only read

- Run here before the push: Task 1's verify command (the Linux container clippy included), Apple clippy of `apps/sucrose` for arm64 and x86_64, Windows workspace clippy, `cargo fmt --check`, `cargo test -p sucrose -p sucrose-engine-vlc`, the ignored libVLC `player` and `load` tests on dummy outputs.
- The fixes of "Post-execution review" were made after this plan's first return; their own runs are in their commit messages, and the counting run built and linted their head on all seven targets.
- After the counting run only docs and planning files changed: the plan's record check ran, no code test.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] libVLC showed a GIF as a still picture on every OS**
- **Found during:** Task 1
- **Issue:** the port lacked the legacy player's `:demux=avformat` and `:avcodec-hw=none` (`SE.VlcPlayer/Helper/Gif.cs`), so libVLC's image demuxer opened a GIF. The plan's truth "libVLC plays a GIF" needs it.
- **Fix:** `media_options` gives a file with a GIF's bytes both options. Changes Windows too.
- **Verification:** on Windows with dummy outputs a 2.6 s GIF read as 10 s before and 2.6 s after; run 51815984029.
- **Committed in:** `ae8fe7b7`

**2. [Rule 2 - Missing critical] A libVLC without read permission was chosen instead of falling back**
- **Found during:** Task 1
- **Issue:** the file check passed it, so every start would have failed.
- **Fix:** outside Windows the library and its core have to open for reading (`loader.rs`).
- **Committed in:** `0cf64490`

**3. Outside the plan's file list:** the two fixes above, the product and test files of "Post-execution review", two line checks added to the CI steps (the WKWebView player frame, YouTube's hidden message) and a tolerance argument on `blocks_problem` and `wrong_blocks`.

**Total deviations:** 2 auto-fixed (1 bug, 1 missing critical), plus the post-execution fixes.
**Impact on plan:** the plan's tests and docs as written; no new package.

## Post-execution review

A review of the code before the push and the two red runs led to these commits (`git log 37409a9f..6d298542`). The orchestrator's notes are in its hand-back and review files; they are not part of the repository.

Before the first run: `8730efe5` (YouTube theme properties in WKWebView), `1e26b3b8` (libVLC plays a file again after its 65535 repeats), `a5e18220` (the held frame of a short GIF ends after a Heavy resume), `1fcd8ec6` (animated PNG on libVLC recorded), `47cc083d` (GIF pace bound), `be64a3b0` (every libVLC line says which renderer drew), `4eb3ab13` (damaged libVLC forms without the inserted library), `833858d4` (the player step ends its display and names every missing line).

After run 51793481297: `7ccbef16` (a virtual display made for 2x comes at 2x), `2371236d` (libVLC checks measure what they name), `4564fec9` (the last frame after a stopped AVPlayerLooper), `30487ef4` (the service writes its answer to the close request before it ends, every OS), `b1d6928d` (GIF frames on libVLC copied), `92a20b73` (late GIF frames are the test loop's timer).

After run 51807564604: `dfea68ee` (the GIF copy on Windows too), `0fadf3e2` (docs wording), `45aa91c3` (every group of the player checks runs), `6d298542` (an ended video whose layer lacks its last frame is loaded again once).

Product faults a reader has to know:

- The service ended before its answer to the close request was written (every OS).
- libVLC's GIF frames were overwritten in its queue (`:no-avcodec-dr`, every OS).
- The AVFoundation layer could be without a picture of the last frame.
- libVLC stood still after its 65535 repeats.
- YouTube theme properties did nothing in WKWebView.

## What a reader has to know

- **libVLC's pictures on the hosted Macs come from Apple's software renderer that test code inserts.** A normal start there shows nothing and fails after 8 s. FEATURES, ARCHITECTURE and MEASUREMENTS say so.
- For Fill and Uniform to Fill over a Span nothing more than "no black bars" is claimed: both expect the same colours.
- libVLC does not show about the last 300 ms of a GIF pass (measured on Windows), so a GIF of a few long frames may show its first frame only.
- The CPU numbers of the GIF renderer, mpv and libVLC are those of a debug build and software rendering. Late GIF frames are the test loop's own timer on the runner (up to 92 ms late), not the renderer (at most 1 ms a frame).
- The first open of libVLC on a leg took 4.8 to 7.4 s. The renderer's 8 s count playing without a video output, not the open. No first start was above 8 s, so deferred-items has no plugin-cache entry.
- No Heavy pause of libVLC or of the built-in player was run through the service; FEATURES claims only that the copy a Heavy pause takes holds their picture.
- MAC-02 stays out of `requirements-completed`: only 06-51 decides it.

## Issues Encountered

- Two of push 4's three runs were red; see above.
- A download of the pinned arm64 libVLC dmg (57 MB, hash checked) stays in `target/engines/vlc-macos/aarch64/`; it served to check that its `libavcodec_plugin.dylib` holds the `avformat` demuxer.

## Names later plans rely on

No name of the plan was renamed. New:

- Tests of `macos_engines.rs`: `libvlc_is_reported_ready_and_plays_gif_and_video`, `mpv_plays_gif_and_video`, `the_built_in_player_plays_a_video_and_hands_a_webm_to_mpv`, `the_built_in_gif_renderer_plays_under_both_legacy_names`, `a_damaged_libvlc_falls_back_and_says_why`, `the_video_engines_draw_sharp_on_a_2x_display_and_their_part_of_a_span`, `the_app_plays_with_libvlc_and_the_built_in_player`, `the_app_says_why_a_webm_plays_with_mpv`.
- In that file: `Engine` values `VLC`, `MPV`, `BUILT_IN_PLAYER`, `BUILT_IN_GIF`, `BUILT_IN_GIF_VEXANA`; `Stage::{runs, fallbacks}`; `SoftGl`; `shows_within`.
- `common::Extras`, `TestService::start_program_with`; `macos::blocks_problem` and `macos::wrong_blocks` take a tolerance.
- CI steps "macOS player tests (Round C)" (25 minutes) and "macOS YouTube refusal line (Round C)".
- From the post-execution commits: `answers_written` and `the_setup_close_is_answered_when_nothing_is_left_to_close`; `Player::use_up_the_repeats`, `player::stops_at_work`; `SucroseFindPlayerFrame`; the lines `macos_player: moved checks passed`, `macos_player: missing checks passed`, `macos_page: player property checks passed`.
- Real-Mac rows RM-82 to RM-90.

## Threat Model

- T-06-95: three damaged forms of libVLC through the service: reported, fallback, no crash.
- T-06-96: scratch data folders and generated media only.
- T-06-SC: no new package in the plan's commits.

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

## Next

Ready for 06-47. Not proven on a hosted image, with the row that will: libVLC with accelerated OpenGL (RM-68), VideoToolbox (RM-82, RM-83), sound level (RM-84), an unplugged audio device (RM-85), sleep and wake (RM-86), HEVC, HDR and variable frame rates (RM-87), the GIF renderer on ProMotion (RM-88), the loop with hardware decoding (RM-89), Rosetta (RM-90). The maintainer's look at the pictures and the toast is due at the end of the round.

## Self-Check: PASSED

The 22 commits named are ancestors of HEAD, the created fixture and the changed files exist, and `Cargo.lock` is unchanged since the plan's start.
