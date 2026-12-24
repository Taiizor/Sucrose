---
phase: 06-m5-macos
plan: 34
subsystem: infra
tags: [ci, github-actions, macos, cef, libvlc, actions-cache, crash-reports]

requires:
  - phase: 06-m5-macos
    provides: "06-33: the macOS CEF and libVLC pins, fetch-engines' side bundle and vlc folder, the helper path; 06-30: MakeVideo.swift; 06-31: the step times of push 1"
provides:
  - "rust.yml: every macOS leg restores, fetches, places and saves CEF and libVLC below rust-cache; macos-latest also fetches the x86_64 CEF dist"
  - "rust.yml: CEF placed again after the test build with the helper's program checked; CMake and Ninja; H.264 fixtures in target/macos-video"
  - "rust.yml: job limit of 120 minutes for the macOS legs, matrix field engine_tests, free disk lines, a failing last step for an engine that could not be fetched"
  - "The service tests of macOS run with --no-fail-fast; both crash report collections name the test binaries"
affects: [06-35, 06-36, 06-37, 06-41, 06-42, 06-47, 06-48, 06-51]

actuals:
  tokens: 6600
  tasks: 2
  commits: 2
plan_head_before: 74731ebaa4440802b313df96c81554097670fa67
plan_head_after: 6e25e421fc7493452d7a05c72572ba1ec1bbcf96
commits: 2

tech-stack:
  added: []
  patterns:
    - "A fetch step with continue-on-error is paired with a later step that fails the job, so a leg reports everything and stays red"

key-files:
  created: []
  modified:
    - .github/workflows/rust.yml
    - .planning/phases/06-m5-macos/deferred-items.md
    - docs/ARCHITECTURE.md

key-decisions:
  - "The macOS engine caches are keyed by the runner image (matrix.os) and the hash of engines.toml; fetch-engines' marker stays the authority on what a restored folder holds"
  - "Every new step that downloads or compiles has its own time limit (8 to 15 minutes), from the step times of push 1"

requirements-completed: []

coverage:
  - id: D1
    description: "A failing service test file no longer hides the others, and a crash of a test binary uploads its report"
    requirement: "MAC-02"
    verification:
      - kind: other
        ref: "Task 1 <automated> of 06-34-PLAN.md (YAML and deferred-items.md text)"
        status: pass
    human_judgment: true
    rationale: "Only the workflow text was checked; no run has executed these steps (push 2)"
  - id: D2
    description: "CEF and libVLC arrive on every macOS leg through caches below rust-cache, and CEF is placed again after the build"
    requirement: "MAC-02"
    verification:
      - kind: other
        ref: "Task 2 <automated> of 06-34-PLAN.md (step order and conditions) and bash -n over 40 run blocks"
        status: pass
    human_judgment: true
    rationale: "The steps run on GitHub's macOS runners only, at push 2"
  - id: D3
    description: "The x86_64 CEF dist of macOS downloads, matches its SHA256 and extracts"
    requirement: "MAC-02"
    verification:
      - kind: integration
        ref: "cargo xtask fetch-engines --os macos --engine cef --arch x86_64 (real download on Windows, sha256 ok, extracted)"
        status: pass
    human_judgment: false
  - id: D4
    description: "Real minutes and free gigabytes per macOS leg (backstop truth)"
    verification: []
    human_judgment: true
    rationale: "Known only at push 2 (06-37), where an Intel leg above 90 minutes changes to short"

duration: 8min
completed: 2026-12-24
status: complete
---

# Phase 6 Plan 34: The macOS CI legs get the engines of Round C Summary

**rust.yml now brings CEF and libVLC to all three macOS legs through their own caches, gives those legs a 120-minute limit, and closes the two gaps Round B left (fail-fast service tests, missing crash report names); no run has executed any of it yet.**

## Performance

- **Duration:** 8 min
- **Started:** 2026-12-24T22:49:00Z
- **Completed:** 2026-12-24T22:57:06Z
- **Tasks:** 2
- **Files modified:** 3

## Accomplishments

- "macOS service tests that play (Round B)" runs with `--no-fail-fast`; both crash report collections have the new name patterns. The two entries of `deferred-items.md` are resolved in code, with their run evidence pending.
- Matrix fields `limit` (120) and `engine_tests` (`full`, `full`, `short` for macos-26-intel); `timeout-minutes: ${{ matrix.limit || 180 }}`; free disk before the build and at the end.
- CMake and Ninja step, the three-step cache form for CEF and for libVLC, a second CEF placement after "Build the tests" with `test -x` on the helper's program, the H.264 fixtures, and a last step that fails the job when an engine could not be fetched.
- ARCHITECTURE's CI paragraph says what the macOS legs do.

## Task Commits

1. **Task 1 (tracer): the gaps of Round B close and the legs get their budget** - `8431abd4` (ci)
2. **Task 2: CEF and libVLC arrive on every macOS leg** - `6e25e421` (ci)

The tracer gate ran the Task 1 check again after its commit (exit 0) before Task 2.

## Decisions Made

None beyond the plan's. No entry was added to `docs/DECISIONS.md` (the last number stays D-082).

## What was run and what was only read

Run here:
- both `<automated>` commands of the plan (exit 0 each, again after the last commit).
- `bash -n` over the 40 non-pwsh run blocks of the `check` job (no failure).
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` on Windows (no Rust file changed).
- `gh`, reading only: the step times of runs 51661443686 and 51661443612 (CEF download and wrapper build 107 to 296 s, VLC 41 to 90 s).

Only read, or not run at all:
- no workflow was run or dispatched; nothing ran on a Mac. No Sucrose app was started.
- `cargo test` was not run: the plan names no test, and no Rust file changed.
- the Linux container was not used: no `cfg` arm changed.

## Disk

The x86_64 macOS CEF dist fetched by the Task 2 check stays under `target/engines/cef` (archive in `downloads/`, extracted in `156.0.31/cef_macos_x86_64`). E: had 66 GB free afterwards.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Critical] Four more crash report names**
- **Found during:** Task 1
- **Issue:** the plan's truth says every test binary that calls macOS code is named; `autostart`, `os_wallpaper`, `scheduler` and `userinit` of `sucrose-platform` call `sucrose_platform::current()` on macOS and were not in the list.
- **Fix:** `autostart-*`, `os_wallpaper-*`, `scheduler-*` and `userinit-*` added to both `find` commands.
- **Files modified:** .github/workflows/rust.yml
- **Committed in:** `8431abd4`

### Differences from the plan's text

- The new steps "CMake and Ninja (macOS)", the two fetch steps, "Place CEF with the program just built (macOS)" and "Make the H.264 fixtures (macOS)" have `timeout-minutes` of their own (10, 15 and 10, 10, 8). A fetch that runs into its limit counts as failed, and the last step then fails the job.
- ARCHITECTURE: "the three CEF jobs" became "the three Windows CEF jobs", since the macOS legs fetch CEF now.

**Total deviations:** 1 auto-fixed (1 missing critical).
**Impact on plan:** none on its scope.

## Issues Encountered

None.

## Names later plans rely on

No name was renamed.
- Matrix fields: `limit`, `engine_tests` (`full` | `short`; nothing reads it before 06-37).
- Steps: "CMake and Ninja (macOS)", "Restore the pinned CEF (macOS)", "Fetch the pinned CEF and place it (macOS)", "Drop the CEF archive before saving (macOS)", "Save the pinned CEF (macOS)", "Restore the pinned libVLC (macOS)", "Fetch the pinned libVLC and place it (macOS)", "Save the pinned libVLC (macOS)", "Free disk (macOS)", "Place CEF with the program just built (macOS)", "Make the H.264 fixtures (macOS)", "Engines that could not be fetched (macOS)", "Free disk at the end (macOS)".
- Step ids: `cef-mac-cache`, `cef-mac-fetch`, `libvlc-mac-cache`, `libvlc-mac-fetch`.
- Cache keys: `cef-dist-macos-v1-<image>-<hash of engines.toml>`, `libvlc-macos-v1-<image>-<hash of engines.toml>`.
- Folders: `target/macos-video` (tone.mp4 and the others); the program of the video maker is in `$RUNNER_TEMP/make-video/`.

## Next

Not proven yet, and what will prove it (push 2, 06-37):
- CMake and Ninja on each image: the lines "cmake: ..." and "ninja: ..." of "CMake and Ninja (macOS)".
- The caches: a saved entry per image on the first green fetch, and a cache hit on the next run, where fetch-engines prints "up to date".
- The side bundle and the dmg on a Mac: "CEF bundle in ..." and "took libvlc, libvlccore and N plugins out of the image".
- The helper's program: the `ls -l` line of "Place CEF with the program just built (macOS)".
- The video maker on the Rust legs: one JSON line per file in "Make the H.264 fixtures (macOS)".
- Minutes and free gigabytes per leg: the job times and the two "Free disk" steps.
- The new crash report names: only a crash would show them.
- Nothing builds against CEF on macOS before 06-35 (the `cef` crate is a Windows-only dependency at HEAD), so the wrapper build's time on these legs is not seen before then.
- Read from `destinations()`, not run: once rust-cache brings `target/x86_64-apple-darwin/debug` back on macos-latest, the x86_64 fetch also places a side bundle there (a copy of the framework, a helper without a program). It costs disk on that leg only.

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-24*

## Self-Check: PASSED

The modified files, this summary and the two task commits were found (checked after writing).
