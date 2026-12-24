---
phase: 06-m5-macos
plan: 30
subsystem: testing
tags: [macos, wkwebview, wkurlschemehandler, avfoundation, avplayerlooper, avassetwriter, probe, github-actions]

requires:
  - phase: 06-m5-macos
    provides: "Round B (06-09..06-29): the macos-probe workflow, the hosted macOS images and the desktop surface the probe copies"
provides:
  - "job round_c of macos-probe.yml: one process per check under a time limit, round-c.jsonl, logs and pictures as the artifact round-c-<image>"
  - "RoundCWeb.swift: the checks fetch, origin, asks, themes, youtube and stores for WKWebView and the custom scheme"
  - "RoundCVideo.swift: the checks avf, loop, covered and capture, and the covering program cover half|full <seconds>"
  - "xtask/data/macos-fixtures/MakeVideo.swift: the generated H.264 and bare WebM fixtures for target/macos-video"
affects: [06-31, 06-34, 06-36, 06-38, 06-39, 06-42, 06-43, 06-44, 06-47]

actuals:
  tokens: 36700
  tasks: 2
  commits: 3
plan_head_before: f5ee33ad98fc1db68c375807ef4b0e016d289d2a
plan_head_after: 641c03e8a764b31372d2fa76dfe6ad9e15a7b83e
commits: 3

tech-stack:
  added: []
  patterns:
    - "A probe check writes every fact at once to the file of ROUND_C_PARTIAL, so a killed or crashed check still leaves a line in round-c.jsonl"
    - "A WKURLSchemeHandler numbers its tasks and answers on the main thread only a task that stop has not taken away"

key-files:
  created:
    - xtask/data/macos-probe/RoundCWeb.swift
    - xtask/data/macos-probe/RoundCVideo.swift
    - xtask/data/macos-probe/origin/index.html
    - xtask/data/macos-probe/origin/facts.json
    - xtask/data/macos-probe/origin/module.mjs
    - xtask/data/macos-probe/origin/worker.js
    - xtask/data/macos-fixtures/MakeVideo.swift
  modified:
    - .github/workflows/macos-probe.yml

key-decisions:
  - "Every probe check writes its facts to ROUND_C_PARTIAL as it gets them; the check helper appends them when the check prints no result"
  - "round-c-video covered and capture take the path of tone.mp4 as an argument, because both play it"

requirements-completed: []

coverage:
  - id: D1
    description: "The job round_c compiles the three programs, runs every check under a time limit and uploads only results, logs and pictures; probe and round_b are off"
    verification:
      - kind: other
        ref: "the two <automated> python and grep checks of 06-30-PLAN.md"
        status: pass
      - kind: other
        ref: "bash -n over every run block of macos-probe.yml; the check helper run locally against a stand-in program (result, time limit, crash, missing program, same name twice)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The origin spike, the six store themes, YouTube, the permission requests and the website data stores in WKWebView (RoundCWeb.swift)"
    requirement: "MAC-02"
    verification:
      - kind: other
        ref: "bun build parses the page's scripts; the calls script run on the repository's web fixtures builds parsable calls"
        status: pass
    human_judgment: true
    rationale: "The Swift program compiles and runs only on the GitHub macOS runners; push 1 of 06-31 gives the first answer"
  - id: D3
    description: "AVFoundation playback, loop gap, covered and captured windows (RoundCVideo.swift)"
    requirement: "MAC-02"
    verification: []
    human_judgment: true
    rationale: "Nothing on this machine compiles Swift; push 1 of 06-31 gives the first answer"
  - id: D4
    description: "The generated video fixtures (MakeVideo.swift)"
    requirement: "MAC-02"
    verification: []
    human_judgment: true
    rationale: "Nothing on this machine compiles Swift or runs AVAssetWriter; push 1 of 06-31 writes the files for the first time"

duration: 22min
completed: 2026-12-24
status: complete
---

# Phase 6 Plan 30: WKWebView and AVFoundation probe of Round C Summary

**A round_c probe job with two Swift programs and a video maker that will answer on the four hosted macOS images whether WKWebView plays six real store themes from sucrose-wallpaper://, and what WebKit and AVFoundation do when covered, captured, looped or handed a wrong file; none of the Swift has been compiled yet.**

## Performance

- **Duration:** 22 min
- **Started:** 2026-12-24T18:14:57Z
- **Completed:** 2026-12-24T18:36:00Z
- **Tasks:** 2
- **Files modified:** 8

## Accomplishments

- The job `round_c` on the four images; `probe` and `round_b` are off with a comment naming their sections of 06-PROBE.md.
- The origin spike: a page of ours and the six themes of 06-CONTEXT D-57 (7) through a WKURLSchemeHandler that answers like the reply planner of the virtual origin. The themes are fetched by the program itself, on the runner only.
- The AVFoundation, covered window, capture and website data store checks.
- `MakeVideo.swift`, so that no video file is committed.

## Task Commits

1. **Task 1: the origin spike end to end (tracer)** - `c56102f4` (feat)
2. **Task 2: generated videos, covered, captured, looped and wrong files** - `d0721c70` (feat)
3. **Fix after Task 2** - `641c03e8` (fix)

The tracer gate was passed by running the Task 1 check again after its commit (`end-of-phase` mode, automated check only).

## What was run and what was only read

Run here:
- both `<automated>` commands of the plan (exit 0) and every acceptance grep; no private WebKit selector is named;
- `bash -n` over every run block of the workflow;
- the workflow's `check` helper against a stand-in program (a result, a time limit, a crash, a missing program, the same check twice);
- `bun build` over the scripts of the served page and of the probe pages; the property and compatible calls script over the repository's web fixtures;
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` (both exit 0). No Rust file changed, the plan names no test and none was run here.

Only read: the three Swift files (twice; signatures checked against Apple's documentation data). Nothing on this machine compiles Swift. No request was sent to the store or to YouTube from this machine, and no app or window was opened.

## Deviations from Plan

- `round-c-video covered <seconds> [tone.mp4]` and `capture [tone.mp4]` take the video's path (default `../target/macos-video/tone.mp4`): the plan's usage line names none, and both play it.
- `round-c-web` has a second internal mode, `store-child`, the processes that `stores` starts.
- The check helper also keeps partial facts (`ROUND_C_PARTIAL`) and writes `no_result` with the exit status when there are none. The `limited` helper has no `sudo` fallback: nothing in this job runs elevated.
- Each theme is opened with a non-persistent data store, so that one theme's stored data does not reach the next.
- `[Rule 1 - Bug]` The facts step piped `system_profiler` into `head` under `pipefail`; `|| true` added (`641c03e8`).

**Total deviations:** 1 auto-fixed bug in this plan's own file, 4 small additions. No scope change.

## Names later plans rely on

- Workflow: job `round_c`, `OUT` = `round-c-out`, `round-c.jsonl`, the helpers file `$RUNNER_TEMP/round-c.sh` with `limited` and `check <program> <name> <seconds> [arguments]` (the name is the program's first argument), artifact `round-c-<image>`.
- Programs in `$RUNNER_TEMP`: `round-c-web`, `round-c-video`, `make-video <folder>`.
- `round-c-video cover half|full <seconds>` (06-31 starts it over the CEF page; half is the top half of the main screen; it prints nothing and ends by itself).
- Folders: `target/macos-video` (tone.mp4, silent.mp4, odd.mp4, rotated.mp4, short.mp4, vfr.mp4, header.webm, webm-named.mp4), `target/tone-video/Library/tone-video/tone.avi`, the served page `xtask/data/macos-probe/origin/`.

Where the verdict keys of 06-31 are read in `round-c.jsonl`:

| Key | Fact |
|-----|------|
| c_webkit_origin, c_webkit_secure, c_webkit_wasm_webgl, c_webkit_range, c_webkit_sound | `origin`: `words.origin`, `.secure`, `.wasm_webgl`, `.range`, `.sound` |
| c_webkit_storage | the second `origin` line: `words.storage_before` (a value: kept) |
| c_webkit_themes | `themes`: `themes[].shown` and `.result` (`not fetched`), with `control` |
| c_webkit_youtube | `youtube`, `way` scheme and simulated: `word` (also `no-events`, which is neither ready nor an error) |
| c_webkit_store | `stores`: `words.kept`, `words.two_at_once` |
| c_webkit_covered, c_avf_covered, c_app_nap | `covered`: `words.full_frames_per_s`, `.full_ticks_per_s`, `.uncovered_hidden_or_slow`, `.avf`, `.app_nap_gap_ms` |
| c_avf_plays | `avf`: `words` |
| c_avf_loop | `loop`, `way` looper and seek: `longest_gap_ms` |
| c_capture_webkit, c_capture_avf | `capture`: `web.verdict`, `player.verdict` |

## Workflows a push of these commits starts

`macos-probe.yml` (its path filter) and `rust.yml` (its filter has `xtask/**`). `release.yml` does not start. Nothing was pushed.

## Issues Encountered

None.

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

## Next

Not proven yet, and the line of push 1 (06-31) that will prove it:

- The three programs compile: the steps "Compile the WebKit program", "Compile the AVFoundation program", "Compile the video maker" (`compile-*.log` in the artifact).
- The fixtures are written, and the odd size the encoder takes: `make-video.log`.
- The listing and the download of the six themes work with the real store: the `fetch` line (`rules`, `themes[].result`).
- Every answer of the table above: its line of `round-c.jsonl`. A line with `partial` or `no_result` names a check that was killed or crashed; `check-<program>-<name>.log` shows how far it got.
- Points where an Objective-C exception could end a check, to look at first in such a log: `stores` in a program without a bundle, the second `AVPlayerLooper` on a queue that still has items (the last step of `loop looper`, after its gap is written), `asks` without usage texts.

No row was added to 06-REAL-MAC.md; 06-31 adds them.

## Self-Check: PASSED

The eight files exist and the commits `c56102f4`, `d0721c70` and `641c03e8` are ancestors of HEAD.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-24*
