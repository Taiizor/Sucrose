---
phase: 06-m5-macos
plan: 31
subsystem: testing
tags: [macos, cef, libvlc, wkwebview, avfoundation, probe, github-actions]

requires:
  - phase: 06-m5-macos
    provides: "06-30: the round_c job, its check helper, RoundCWeb.swift, RoundCVideo.swift and MakeVideo.swift"
provides:
  - "RoundCCef.mm (host, covered, end, stay), RoundCVlc.swift (play, stop-main) and RoundCSoftGl.c, run by the job round_c"
  - "06-PROBE.md section \"Round C verdict (plan 06-31)\": every c_ key for the four images, its evidence and the plan that reads it"
  - "06-REAL-MAC.md rows RM-63 to RM-68"
affects: [06-33, 06-35, 06-36, 06-37, 06-38, 06-39, 06-41, 06-42, 06-43, 06-44, 06-46, 06-47]

actuals:
  tokens: 35970
  tasks: 3
  commits: 8
plan_head_before: f79f4040cf0e9fe0aa7a6361e82178386396b7a7
plan_head_after: 271809e1ca7692e529d109cd6b8b5f45e70a3ece
commits: 8

tech-stack:
  added: []
  patterns:
    - "A CEF side bundle beside a plain program: framework in the versioned layout, one helper app that is a copy of the program"
    - "A probe that needs OpenGL on a hosted image interposes CGLChoosePixelFormat in its own process only, and says which run a value came from"
    - "A picture of a page is read by two routes (the own window's copy and screencapture) with a flat colour WebGL canvas as control"

key-files:
  created:
    - xtask/data/macos-probe/RoundCCef.mm
    - xtask/data/macos-probe/RoundCVlc.swift
    - xtask/data/macos-probe/RoundCSoftGl.c
  modified:
    - .github/workflows/macos-probe.yml
    - xtask/data/macos-probe/RoundCWeb.swift
    - xtask/data/macos-probe/RoundCVideo.swift
    - .planning/phases/06-m5-macos/06-PROBE.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md

key-decisions:
  - "06-CONTEXT D-58: go on with sucrose-wallpaper:// although fewer than four themes showed on three images; what stayed black was WebGL alone"
  - "CEF's helper app holds a copy of the program, never a link: CEF resolves browser_subprocess_path with realpath"
  - "c_vlc_draws is yes by the run with the interposed software renderer; as the images are, libVLC draws on none of them"

requirements-completed: []

coverage:
  - id: D1
    description: "CEF 156.0.31 in the layout Sucrose will use: start, pictures, keychain, covered page, end of the helpers"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "macOS probe run 51661443686, checks round-c-cef host, covered and end on the four images"
        status: pass
    human_judgment: false
  - id: D2
    description: "libVLC 3.0.24 out of the dmg: draws, is captured, stops"
    requirement: "MAC-02"
    verification:
      - kind: e2e
        ref: "macOS probe run 51661443686, checks round-c-vlc play and stop-main"
        status: pass
    human_judgment: true
    rationale: "The values that say yes come from a run with an interposed software renderer; as the images are, nothing draws. A real GPU is RM-68"
  - id: D3
    description: "The Round C verdict in 06-PROBE.md and the six real-Mac rows"
    requirement: "MAC-02"
    verification:
      - kind: other
        ref: "the <automated> command of Task 3 of 06-31-PLAN.md (stops: ['A'], exit 0)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The six theme pictures look like the themes in the store"
    requirement: "MAC-02"
    verification: []
    human_judgment: true
    rationale: "Backstop truth of the plan: the maintainer looks at theme-1.png to theme-6.png of one image at the end of the round (macos-15 showed all six)"

duration: 157min
completed: 2026-12-25
status: complete
---

# Phase 6 Plan 31: CEF and libVLC probe and the Round C verdict Summary

**On the four hosted images CEF 156.0.31 starts from a side bundle with a copied helper and no keychain window, libVLC 3.0.24 draws and stops only with a software renderer interposed, WKWebView's custom scheme passes while WebGL themes stay black on three images, and macOS asked about the local network at CEF's first start on the arm64 images.**

## Performance

- **Duration:** 157 min from the first task to this file, most of it waiting for three pushes and their runs
- **Started:** 2026-12-24T18:44:00Z
- **Completed:** 2026-12-24T21:21:27Z
- **Tasks:** 3
- **Files modified:** 8

## Accomplishments

- `RoundCCef.mm` and `RoundCVlc.swift` with their steps in the job `round_c`; push 1 ran them on the four images.
- Every `c_` key has a value for all four images; none is `unknown`.
- Stop A was met and answered by the maintainer (D-58); stops B and C are not met.
- RM-63 to RM-68 in 06-REAL-MAC.md.

## Task Commits

1. **Task 1: CEF in Sucrose's layout (tracer)** - `8c80aa42` (feat)
2. **Task 2: libVLC out of the dmg** - `5b21be59` (feat)
3. **Task 3: push 1 and the verdict** - `1167b367`, `02cb6e8e` (fixes from two read-only reviews before the first push), `a1d2313e` (fix for the repeat), `271809e1` (docs: verdict and rows)

The tracer gate was passed by the Task 1 check after its commit (`end-of-phase` mode, automated check only). `commits` above is the measured count since the plan's base and includes two commits of the orchestrator: `f2e2572e` (the IPC test repair) and `8eb1e5fe` (D-58).

## The CI runs

| Run | Commit | Result |
|-----|--------|--------|
| macOS probe 51651732586 (push 1) | 02cb6e8e | success, four jobs, 18.9 to 33.3 min, no failed step |
| Rust 51651732553 | 02cb6e8e | **failure**, leg macos-26-intel only |
| macOS probe 51661443686 (push 1, repeat 1; the verdict's run) | f2e2572e | success, four jobs, 18.7 to 29.7 min, no failed step |
| Rust 51661443612 | f2e2572e | success, all legs |

The failure of Rust run 51651732553, step "Test", verbatim: `unix::tests::sockets::a_peer_of_another_user_is_dropped_without_ending_accept` FAILED at `crates/sucrose-ipc/src/unix.rs:906:22: a read timeout: Os { code: 22, kind: InvalidInput, message: "Invalid argument" }`. This plan changed no Rust source. The orchestrator read it as a race of the test (macOS answers `setsockopt` with EINVAL once the peer has closed), repaired the test only in `f2e2572e`, and the leg is green in run 51661443612.

## The verdict

```
c_run_probe: 51661443686
c_webkit_origin: macos-latest=ok macos-15=ok macos-15-intel=ok macos-26-intel=ok
c_webkit_secure: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
c_webkit_wasm_webgl: macos-latest=wasm+webgl2+webgl1 macos-15=wasm+webgl2+webgl1 macos-15-intel=wasm macos-26-intel=wasm
c_webkit_storage: macos-latest=kept macos-15=kept macos-15-intel=kept macos-26-intel=kept
c_webkit_range: macos-latest=ranged macos-15=ranged macos-15-intel=ranged macos-26-intel=ranged
c_webkit_sound: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
c_webkit_themes: macos-latest=3of6:2,3,4 macos-15=6of6 macos-15-intel=2of6:1,2,3,4 macos-26-intel=3of6:2,3,4
c_webkit_youtube: macos-latest=scheme:error153+simulated:error150 macos-15=scheme:error153+simulated:error150 macos-15-intel=scheme:error153+simulated:error150 macos-26-intel=scheme:error153+simulated:error150
c_webkit_store: macos-latest=kept+shared macos-15=kept+shared macos-15-intel=kept+shared macos-26-intel=kept+shared
c_webkit_covered: macos-latest=0f+1t macos-15=0f+1t macos-15-intel=0f+1t macos-26-intel=0f+1t
c_cef_covered: macos-latest=0f+1t macos-15=0f+1t macos-15-intel=0f+0t macos-26-intel=0f+0t
c_avf_covered: macos-latest=plays macos-15=plays macos-15-intel=plays macos-26-intel=plays
c_app_nap: macos-latest=210 macos-15=200 macos-15-intel=196 macos-26-intel=183
c_avf_plays: macos-latest=h264:yes+avi:yes+webm:no macos-15=h264:yes+avi:yes+webm:no macos-15-intel=h264:yes+avi:yes+webm:no macos-26-intel=h264:yes+avi:yes+webm:no
c_avf_loop: macos-latest=looper:141+seek:170 macos-15=looper:168+seek:177 macos-15-intel=looper:236+seek:235 macos-26-intel=looper:363+seek:688
c_capture_webkit: macos-latest=held macos-15=held macos-15-intel=held macos-26-intel=held
c_capture_avf: macos-latest=held macos-15=held macos-15-intel=held macos-26-intel=held
c_capture_vlc: macos-latest=held macos-15=held macos-15-intel=held macos-26-intel=held
c_capture_cef: macos-latest=held macos-15=held macos-15-intel=held macos-26-intel=held
c_vlc_draws: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
c_vlc_stop: macos-latest=main:ok+thread:ok macos-15=main:ok+thread:ok macos-15-intel=main:ok+thread:ok macos-26-intel=main:ok+thread:ok
c_cef_starts: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
c_cef_layout: macos-latest=copy macos-15=copy macos-15-intel=copy macos-26-intel=copy
c_cef_protocol: macos-latest=yes macos-15=yes macos-15-intel=yes macos-26-intel=yes
c_cef_gl: macos-latest=ANGLE-Metal macos-15=ANGLE-Metal macos-15-intel=none macos-26-intel=none
c_cef_keychain: macos-latest=silent macos-15=silent macos-15-intel=silent macos-26-intel=silent
c_cef_end: macos-latest=0.21 macos-15=0.2 macos-15-intel=0.17 macos-26-intel=0.21
```

The maintainer's answer to stop A, as it stands in 06-CONTEXT.md:

> **D-58:** Answer to the stop of plan 06-31 (confirmed by the maintainer on 2026-12-25): stop A (page origin) was met because fewer than four of the six store themes showed a picture on three of the four hosted images (probe runs 51651732586 and 51661443686). The custom scheme itself passed on every image (page, files, modules, worker, sound, video, stored data), and all six themes showed on macos-15. What stayed black was WebGL alone: both Intel images have no WebGL in any engine, and on macos-latest (macOS 26, paravirtual GPU) WKWebView shows no WebGL canvas, not even a flat colour control page, while CEF shows it there. The maintainer chose to go on with `sucrose-wallpaper://` as planned: WKWebView is built on it, no loopback server is opened, whether WebGL themes show in WKWebView on a real Mac is a row of 06-REAL-MAC.md, and until then docs/FEATURES.md calls it not proven. CEF stays the web default (D-20). — **Reversibility:** reversible — the origin is one module of the shared web core.

**For the maintainer and 06-44 to know:** `c_vlc_draws=yes` is not true of the images as they are. Both libVLC video outputs demand accelerated OpenGL, so the `yes` comes from the run with Apple's software renderer interposed, as the orchestrator set for the verdict. Stop B was therefore not raised; RM-68 keeps the question of a real GPU.

## What was run and what was only read

Run here:
- the three `<automated>` commands of 06-31 (all exit 0) and the two of 06-30 after each change to its programs; `bash -n` over every run block of `round_c`;
- `g++ -fsyntax-only` over the CEF C++ classes against the pinned macOS headers (before the first push; the lines added to the command line for the repeat were only read against `cef_command_line.h`), `gcc -fsyntax-only` over `RoundCSoftGl.c` against stub headers, `bun build` over the probe pages' scripts;
- both CEF archives downloaded and their SHA256, SHA1 and size checked against the plan and the maker's index;
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` on Windows (both exit 0). The plan names no test and none was run here.

On the GitHub runners only: every Swift, Objective-C++ and C program. All compiled on all four images.

Only read: the CEF, VLC and Chromium sources named in 06-PROBE.md, and the orchestrator's research on the local network question. No app was started on this machine.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The programs of 06-30 and 06-31 could answer for the wrong reason**
- **Found during:** Task 3, two read-only reviews before the first push
- **Issue:** the covered page was measured only while sound played; a cover that never appeared, a file with sound and no picture, slow theme calls and a missing screen picture gave false words; libVLC could not draw for lack of accelerated OpenGL; a linked CEF helper cannot work; an autoreleased array could keep CEF's view alive; the context wait could end too early
- **Fix:** `1167b367` and `02cb6e8e`; new file `RoundCSoftGl.c`, outside the plan's files_modified
- **Verification:** run 51651732586

**2. [Rule 1 - Bug] Run 51651732586 left stop A without a cause**
- **Found during:** Task 3, reading the artifacts
- **Issue:** one picture route per theme, no WebGL control, a theme not fetched after a timeout, a theme that draws only on pointer moves, and `stores` crashing at the end
- **Fix:** `a1d2313e`: both routes, a green WebGL canvas in WKWebView and CEF, pointer events made in the page, two more tries for a download, a data store made before the class method; Cast discovery switched off in the CEF probe to test the local network question
- **Verification:** run 51661443686

**Total deviations:** 2 groups of fixes in probe code, one new probe file. No product code changed.

## Findings the later plans need

The full list with its sources is in 06-PROBE.md, "What it means for the plans of Round C". The ones that change a plan's work:

- **06-36, 06-37:** macOS asked about devices on local networks at CEF's first start (arm64 images). Cast is not the cause. Most probably Chromium's `AsyncDns`, not proven: add `MediaRouter,AsyncDns` to `disable-features` and set `alternate_error_pages.enabled` to false. A home-network page still raises it.
- **06-47:** the covered 50 ms timer had gaps of about 200 ms, and `beginActivity` did not shorten them on any image in either run.
- **06-44, 06-46:** a hosted image shows libVLC only with the interposer of `RoundCSoftGl.c` in test code; otherwise it stays a real-Mac row. Stopping on the main thread without a video output hung on both Intel images.
- **06-38:** the YouTube rule of D-57 (4) is met (scheme 153, https 150).
- **06-39:** make a data store before any class method of `WKWebsiteDataStore` (crash, run 51651732586); refuse the permission requests, which otherwise raise macOS's questions.
- **06-33, 06-35:** the helper is a copy.

## Names later plans rely on

New, none renamed:
- Programs in `$RUNNER_TEMP`: `round-c-cef host|covered|end|stay <side bundle> <page>`, `round-c-vlc play|stop-main <folder> <file>`, `soft-gl.dylib` with `ROUND_C_GL=<library>`, the folder `vlc` (libvlc.dylib, libvlccore.dylib, plugins/), the side bundle `Sucrose CEF.app` with `Contents/Frameworks/Sucrose Helper.app`.
- Workflow: `$RUNNER_TEMP/round-c-cef.sh` (`lay_out_helper copy|symlink`, `end_helpers`, `host_started`); the steps "Download CEF and build its wrapper", "Compile the CEF program", "Lay out the CEF side bundle", "Download VLC and take libVLC out of it", "Compile the libVLC program" and the CEF and libVLC checks.
- Words added to 06-30's checks: `full_silent_frames_per_s`, `full_silent_ticks_per_s`, `app_nap_gap_silent_ms`; the fact `full_with_activity` is now `full_silent_with_activity`.

## Workflows a push of these commits starts

`macos-probe.yml` and `rust.yml` (`xtask/**`). The orchestrator pushed twice; this executor pushed nothing. The commit `271809e1` and this file's commit start no workflow.

## Issues Encountered

- The first local download of the macos-latest artifact of run 51661443686 was cut off inside `theme-2-own.png` (48 of 75 files). `round-c.jsonl` was complete; the artifact was downloaded again with `gh run download` and matches.

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

## Next

Not proven by this plan, and what will prove it:

- That `AsyncDns` is the cause of the local network question: 06-37's test on a runner, RM-67 on a Mac.
- WebGL themes in WKWebView and CEF on a real GPU (RM-63, RM-64), a covered wallpaper on a real desktop (RM-65), YouTube on a person's network (RM-66), libVLC with accelerated OpenGL (RM-68).
- MAC-02 stays out of requirements-completed: only 06-51 decides it.

## Self-Check: PASSED

The three new files exist, and the commits `8c80aa42`, `5b21be59`, `1167b367`, `02cb6e8e`, `a1d2313e`, `271809e1`, `f2e2572e` and `8eb1e5fe` are ancestors of HEAD.
