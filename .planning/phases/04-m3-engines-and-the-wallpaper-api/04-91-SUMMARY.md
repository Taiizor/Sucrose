---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 91
subsystem: gap-closure-maintainer-check
tags: [maintainer-checkpoint, gap-closure, mpv, libvlc, webview2, media-foundation, application, release-build]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-84..04-90: the mpv deny-list, the Use in place with the new theme's set (D-050), the libVLC set, the Application capability, the bounded vertical-blank wait, the WebView2 page volume"
provides:
  - "The gap-closure round proven on the maintainer's machine: U1..U5 (unattended) and K1 and K2 (the maintainer's Uses on mpv and libVLC) with the log checks L1..L5"
  - "PROP-02, PROP-05, PLAY-02, ENG-05, DESK-05 and TYPE-06 marked Complete by the Complete rule, case 1"
  - "Finding F-91-1: a Use in place on libVLC shows about 1 to 2 s of black before the new theme's first frame (open, for /gsd-debug)"
affects: [verify-work, phase-4-verification]
plan_head_before: 1f6dc91dca4221f23e07bb2ea69e0f13e8fdd0d7
plan_head_after: 7bbc094400099a02d9555862a9c1d5807ed3e150
actuals:
  tokens: 9500
  tasks: 3
  commits: 1
tech-stack:
  added: []
  patterns:
    - "A check plan splits the run: the executor prepares scratch folders and stops at a ready gate; the orchestrator runs the unattended steps and the maintainer's steps; a second executor only reads logs and writes docs"
key-files:
  created: []
  modified:
    - docs/FEATURES.md
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md
key-decisions:
  - "PROP-02, PROP-05, PLAY-02, ENG-05, DESK-05 and TYPE-06 are Complete by the rule, case 1: U1..U5, K1, K2 and L2..L4 passed on the plan's own criteria; the libVLC black stretch (F-91-1) is recorded as a finding and is not one of K2's pass criteria"
  - "No claim of a seamless libVLC switch is made anywhere in the docs; the FEATURES rows say the libVLC switch is in place but shows about 1 to 2 s of black"
requirements-completed: [PROP-02, PROP-05, PLAY-02, ENG-05, DESK-05, TYPE-06]
coverage:
  - id: D1
    description: "A Use between two mpv themes applies the second theme's set (saturation -100 against brightness 60) in the running renderer with no restart of the wallpaper"
    requirement: PROP-02
    verification:
      - kind: integration
        ref: "cargo test --release -p sucrose --test engines -- --ignored a_use_between_two_mpv_themes_applies_the_second_themes_set (u2c.log: 3 passed)"
        status: pass
      - kind: manual_procedural
        ref: "K1 replies and the Renderer log: 12 source loaded, each with theme set applied from_working_copy=true, one engine start"
        status: pass
    human_judgment: true
    rationale: "That the picture shows the second theme's own values is the maintainer's visual judgment; the log shows the set applied"
  - id: D2
    description: "A Use between two libVLC themes applies the second theme's set in the running renderer with no restart of the wallpaper; the switch shows about 1 to 2 s of black (F-91-1)"
    requirement: PROP-05
    verification:
      - kind: integration
        ref: "cargo test --release -p sucrose --test engines -- --ignored a_use_between_two_vlc_themes_applies_the_second_themes_set (u2c.log: 3 passed)"
        status: pass
      - kind: manual_procedural
        ref: "K2 replies and the Renderer log: 6 source loaded, each with theme set applied from_working_copy=true, no engine start between them; vlc first frame 334 to 2348 ms"
        status: pass
    human_judgment: true
    rationale: "The values on screen and the black stretch are the maintainer's visual judgment"
  - id: D3
    description: "No mpv alias or file option escapes the deny-list; the second set replaces the first on real libmpv and libVLC; a respawned renderer starts from the current working copy"
    requirement: PROP-05
    verification:
      - kind: integration
        ref: "u1.log (888 options checked), u2a.log, u2b.log, u2c.log"
        status: pass
    human_judgment: false
  - id: D4
    description: "A WebView2 page takes the Sucrose volume from its page script; every session stays at level 1.000 and the peak at 30 is 0.30 of the peak at 100"
    requirement: PLAY-02
    verification:
      - kind: integration
        ref: "cargo xtask audio-probe runs u5-30, u5-100, u5f-30, u5f-100 (tone and tone-frame)"
        status: pass
    human_judgment: false
  - id: D5
    description: "The built-in player stops without vertical blanks on the real monitor (231, 223, 223 ms) and plays a video; no sucrose.exe is left"
    requirement: ENG-05
    verification:
      - kind: integration
        ref: "cargo test --release -p sucrose-engine-mf --test stretch -- --ignored; a_video_plays_on_media_foundation (u3a.log, u3b.log)"
        status: pass
    human_judgment: false
  - id: D6
    description: "The release service reports embed_application: true on an Application wallpaper and starts the renderer"
    requirement: TYPE-06
    verification:
      - kind: other
        ref: "u4-logs: capabilities line, engine started engine=Application, application window embedded"
        status: pass
    human_judgment: false
duration: 32min
completed: 2026-12-01
status: complete
---

# Phase 04 Plan 91: The gap-closure round proven on the maintainer's machine Summary

**Six requirements were proven on the release build (the mpv deny-list sweep of 888 options, real-engine Use tests, stop times of 231/223/223 ms, the Application capability line, WebView2 page volume at a peak ratio of 0.30, and the maintainer's Uses on mpv and libVLC), and one new finding was recorded: a libVLC Use in place shows about 1 to 2 s of black (F-91-1).**

## Performance

- **Duration:** about 32 min of executor and orchestrator wall time (Task 1 at 21:58Z, the unattended run 22:07-22:13Z, the maintainer's run 22:13-22:21Z, this write-up 22:21-22:30Z)
- **Started:** 2026-12-01T21:58Z (approximate)
- **Completed:** 2026-12-01T22:30Z (approximate)
- **Tasks:** 3 (Task 1 preparation, Task 2 ready gate, Task 3 the maintainer's run, log checks and docs)
- **Files modified:** 2 (docs/FEATURES.md, deferred-items.md) plus this SUMMARY and the planning state files

## Accomplishments

- Task 1 prepared the release build and three scratch folders without running anything; the orchestrator ran U1..U5 unattended and the maintainer ran K1 and K2 on the release Portal.
- U1..U5 and K1 and K2 passed on the plan's own criteria; the log checks L1..L5 were run on the copied logs (below).
- PROP-02, PROP-05, PLAY-02, ENG-05, DESK-05 and TYPE-06 are listed in requirements-completed (Complete rule, case 1).
- The 04-75 Use gap and the 04-81 F6 capability line are closed in deferred-items.md; F-91-1 and two informational observations are opened.

## Task 1 proofs (first executor, nothing ran)

| Step | Result |
|---|---|
| U0 | HEAD 1f6dc91d with the SUMMARYs of 04-84..04-90; `git status --porcelain` empty for crates, apps, xtask, Cargo.toml and Cargo.lock; `cargo build --release -p sucrose -p sucrose-portal` ok (1 min 46 s, target/gap91-build.log); `cargo test --release -p sucrose-engine-mpv -p sucrose-engine-vlc -p sucrose-engine-mf -p sucrose --no-run` ok (target/gap91-norun.log) |
| Scratch | target/gap-use (Engine.Video MpvPlayerLive; Library.Selected and the DISPLAY1 Theme tone-video; WallpaperVolume 100; library holds tone-video and video-file with the 04-81 tone.mp4), target/gap-f6 (Engine.Application AuroraLive; app-plain; 100), target/gap-wv2 (Engine.Web WebViewLive; tone; WallpaperVolume 30; tone-frame present). Generated with `cargo xtask synth-library ... --display-mode PerDisplay --assign` so DISPLAY1 is the only assignment, under its stable monitor id; all 15 `*Performance` keys of Backgroundog read back as Resume |
| Working copies | target/gap-use/Properties: `video-fileMpvPlayer` (PropertyList.saturation.value -100), `tone-videoMpvPlayer` (PropertyList.brightness.value 60), `video-fileVlcPlayer` (saturation -100), `tone-videoVlcPlayer` (brightness 60); each is the built-in set with that one value changed, parsed back |
| Nothing ran | no Log folder in any scratch folder, target/gap-checks empty, no Rust Sucrose process |
| Screen saver | SCRNSAVE.EXE had no value (read-only; ScreenSaveTimeOut 60); not changed |

## Ready gate (Task 2)

Presented in Turkish at 22:06Z with HEAD hash 1f6dc91d and the screen saver value "boş" (empty). The gate verify passed before it (no Rust Sucrose process, no Log folder, target/gap-checks empty). Reply, verbatim: "start" (translation: "start").

## Unattended steps (run by the orchestrator, 22:07-22:13Z, outputs in target/gap-checks)

| Step | Outcome and pass line |
|---|---|
| U0b | SCRNSAVE.EXE: "ERROR: The system was unable to find the specified registry key or value." (no value, screen saver off); no legacy C# process in tasklist |
| U1 | `test result: ok. 1 passed; 0 failed`; `checked options=888 aliases=24 file_options=44 removed=14` (at least 300). PASS |
| U2 | u2a `ok. 1 passed`, u2b `ok. 1 passed`, u2c `ok. 3 passed; 0 failed` with `engine started engine="Mpv"` printed 6 times and `engine="Vlc"` 2 times (two slots: DISPLAY1 and DISPLAY9 attached), no skip, no panic; 0 sucrose.exe afterwards. PASS |
| U3 | u3a `ok. 3 passed` with `stop returned elapsed_ms=` 231, 223, 223 (all under 2000); u3b `ok. 1 passed` with `engine started engine="MediaFoundation"` on both slots; 0 sucrose.exe afterwards. PASS |
| U4 | release `sucrose.exe --no-portal` on target/gap-f6, 12 s: the Service log's `capabilities=` line has `embed_application: true`; the Renderer log has `application window embedded class=SucroseAppFixture` and `engine started engine="Application"`; the fixture app had already exited with its renderer (taskkill found no app_wallpaper.exe); no sucrose.exe or app_wallpaper left. PASS |
| U5 | release service on target/gap-wv2, probe 8000 ms, the service killed with taskkill while playing each time, 0 sucrose.exe after each kill: tone at 30 40 lines all `level=1.000`, max audible 0.006000; tone at 100 40 lines `level=1.000`, max 0.020000 (ratio 0.30); tone-frame at 30 39 lines `level=1.000`, max 0.006005; tone-frame at 100 40 lines `level=1.000`, max 0.020017 (ratio 0.30). Every run's Renderer log has `engine started engine="WebView2"` and `page volume applied level=30` (or 100). PASS |

Observation (not a pass criterion): each U5 run also logged `page volume applied level=0` first, 0.07 to 1.3 s before the target level (u5-30: 22:11:34.889Z level=0, 22:11:35.178Z level=30). Every probe line still read level 1.000 and no audible effect was measured. Recorded in deferred-items.md as informational.

## The maintainer's run (Task 3; the orchestrator started the release Portal with focus at 22:13:05Z on target/gap-use, SUCROSE_LOG=info)

Ready lines before K1: the Service's `wallpaper placed monitor=\\.\DISPLAY1 ... theme="tone-video"` and the Renderer's `engine started engine="Mpv"` (22:13:09Z).

### Replies (verbatim, with translations)

| Step | Reply (verbatim) | Translation | Notes |
|---|---|---|---|
| Gate | "start" | "start" | 22:06Z |
| K1 | "k1 done fakat çok parlaktan kastı anlamadım" | "k1 done, but I did not understand what 'very bright' meant" | The orchestrator explained in Turkish that "very bright" is brightness +60 (clearly lighter, washed out) and that video-file is colourless at normal brightness, and asked two questions |
| K1 (follow-up) | "1 evet 2 evet" | "1 yes 2 yes" | (1) tone-video looked clearly lighter and washed out than normal: yes; (2) video-file was colourless (grey) at normal brightness: yes. The maintainer made three more mpv Uses at 22:17:07-09Z while checking again |
| K2 | "parlaklık ve grilik done fakat tema geçişinde gözle görünür süre siyahlık kalıyor" | "brightness and greyness done, but at the theme switch a visible stretch of black remains" | |
| K2 (follow-up) | "1 sadece libVLC 2 yaklaşık 1-2 saniye" | "1 only libVLC, 2 about 1-2 seconds" | (1) the black was only on libVLC, not on mpv; (2) it lasted about 1 to 2 seconds |

Stopped 22:21:36Z: taskkill of sucrose-portal.exe (1) and sucrose.exe (2); tasklist shows no sucrose, sucrose-portal or app_wallpaper. Logs copied to target/gap-checks/k-logs (Portal, Renderer-0, Service for 2026-12-01; the Service and Renderer logs are not empty: 29781 and 50104 bytes).

## Log findings (target/gap-checks/k-logs; every check first confirmed the Service and Renderer logs exist and are not empty)

The logs run to 22:21:11Z. The maintainer kept using the Portal after the K2 steps (22:20:47Z to 22:21:11Z, nine more Uses and one more engine change to libVLC, beyond the instructions). L2 and L3 are read per window: K1 (22:13:09Z to 22:18:00Z), K2 (22:18:01Z to 22:19:38Z) and the extra window.

- **L1** `panicked`: 0 in all three logs. ERROR lines: 9, all in the extra window at 22:20:49Z, 22:20:50Z and 22:20:51Z, three per failed start: `libmpv: Failed to recognize file format`, `the video cannot be played error=unrecognized file format`, `the video could not be played, the renderer exits as a failed start`. One Use in the extra window was onto a video the player cannot play (the Renderer log does not name the theme; the scratch library holds themes with placeholder video bytes, the only unplayable files in it); the service restarted the renderer three times (`class=StartFailed decision=Restart`, 500 ms, 1 s, 500 ms) until the next Use played. WARN lines: 13 (`client removed during hook handling` at each mpv start, `playback ended with an error` for the unplayable video, `no wallpaper, the service waits in the tray`). No ERROR or panic line occurs in the K1 or K2 windows. The plan asks for ERROR lines to be quoted, which is done; the failed-start loop is recorded as an informational observation. Pass.
- **L2** K1 window: one `engine started engine="Mpv"` (22:13:09Z). K2 window: one `engine started engine="Vlc"` (22:18:01Z) after `setting changed setting=VideoEngine(VlcPlayerLive)` and `engine changed, the wallpaper restarts`: the one expected restart of the K2 instructions. Back to mpv at 22:19:38Z (engine changed, restart, `engine started engine="Mpv"`). No engine start between Uses of one engine in K1 or K2. In the extra window: three Mpv starts (the failed-start restarts) and one Vlc start at 22:21:01Z (the maintainer's own engine change). Pass.
- **L3** K1 window: 12 `source loaded`, each followed by `theme set applied controls=13 written=17 restored=0 failed=0 refused=0 from_working_copy=true` (restored=0 is expected: both working copies are full built-in sets, so the new set writes every name). K2 window: 6 `source loaded`, each followed by `theme set applied controls=9 written=6 restored=6 failed=0 not_applied=0 from_working_copy=true`. Whole run: 26 `source loaded`, 26 `theme set applied`, 25 with `from_working_copy=true`; the one with `from_working_copy=false` is the Use onto the unplayable video in the extra window (a theme with no working copy gets its defaults, `written=17`). Pass.
- **L4** The Service's `theme used kind=Some(Video) transition=LoadSource renderers=1` for every Use: 12 in K1, 6 in K2 (22:18:09Z to 22:19:00Z), 9 in the extra window; `LoadSource` is the in-place transition. Pass.
- **L5** One `wallpaper placed monitor=\\.\DISPLAY1 ... theme="tone-video" rect=[0, 0, 1920, 1080]` (22:13:09Z), DISPLAY1 only; DISPLAY9 was attached and had no assignment. Pass.
- `vlc first frame elapsed_ms=` after each libVLC start or Use: 1484 (engine start), then 351, 1235, 1284, 372, 334, 2348 for the six K2 Uses; after the extra engine change 341 (start), then 1240, 326, 318, 317.

## Requirement parts x engine (outcome of each cell)

| Part (requirement) | mpv | libVLC | built-in video (Media Foundation) | CEF | WebView2 | built-in GIF | Application |
|---|---|---|---|---|---|---|---|
| A Use applies the new theme's set or its defaults without a restart (PROP-02, PROP-05) | passed: 04-85 tests; U2; K1 (12 Uses, one engine start) | passed on the criteria (values, no restart): 04-86 tests; U2; K2 (6 Uses, no engine start between them). Note: the maintainer saw about 1 to 2 s of black before each new first frame (F-91-1), so the libVLC switch is in place but not seamless | n/a: no property set (kind_for); 04-86 test | n/a in place: a Use restarts it with the new assignment; 04-86 test | n/a: as CEF | n/a: as CEF | n/a: no property set |
| A respawned renderer starts from the current working copy (WR-01; PROP-02) | passed: U2 `a_restarted_renderer_starts_from_the_working_copy_made_after_its_start` (3 passed) | passed: 04-86 unit test (the same service path) | n/a: no set | passed: 04-86 unit test (the same service path) | passed: 04-86 unit test | n/a: no set | n/a: no set |
| No alias or file option escapes the mpv deny-list (PROP-05, T-04-110) | passed: 04-84 tests; U1 (888 options) | n/a: mpv only | n/a | n/a | n/a | n/a | n/a |
| A killed renderer leaves no lowered per-executable level (PLAY-02, FLAG-04-51) | n/a: its own sucrose.exe session, restored at the next start (D-045 amendment of 2026-11-30) | n/a: as mpv | n/a: as mpv | n/a: sucrose.exe sessions, unchanged | passed: 04-89 desktop tests; U5 (every session level 1.000; peak ratio 0.30 at 30 against 100, both fixtures) | n/a: no sound | n/a: accepted residual T-04-172 (AR-04-18) |
| The player stops without vertical blanks (ENG-05, DESK-05, T-04-179) | n/a | n/a | passed: 04-88 tests; U3 (stop 231, 223, 223 ms; a video plays) | n/a | n/a | n/a | n/a |
| The Application capability is reported (TYPE-06, F6) | n/a | n/a | n/a | n/a | n/a | n/a | passed: 04-87 tests; U4 (`embed_application: true`) |

## Marks by the Complete rule

The shared rule, verbatim: (1) the run finished and every proof of the requirement's last part passed → the SUMMARY lists it in `requirements-completed`; (2) the run finished but a proof of the requirement measured a FAIL or a step of it was not checked (for example no playlist link, an unreachable site, a debug fix that has not landed) → the SUMMARY's front matter says `status: complete` (the run finished), the requirement is left out of `requirements-completed`, and the failure or the unchecked step is recorded verbatim and flagged for /gsd-verify-work; (3) the run was skipped or did not finish → a halted SUMMARY (`status: halted`) with `requirements-completed: []`. This plan's additions: U1..U5 count as cells; PROP-02 and PROP-05 are listed when U1, U2, K1, K2 and L2..L4 passed; PLAY-02 when U5 passed; ENG-05 and DESK-05 when U3 passed with no sucrose.exe left; TYPE-06 when U4 passed.

The run finished (case 1 or 2 applies). Every step of every listed requirement ran and passed:

- **PROP-02, PROP-05:** U1, U2, K1, K2 and L2..L4 passed. F-91-1 (the libVLC black stretch) is a finding about the D-26 switch, not one of K2's pass criteria (the second theme's own values on each Use, no restart between Uses of one engine); it is not a proof of PROP-02 or PROP-05 that measured a FAIL, so they are listed. The orchestrator read the rule the same way.
- **PLAY-02:** U5 passed in all four runs (the `level=0` write before the target level is an observation, not a failed pass line).
- **ENG-05, DESK-05:** U3 passed with no sucrose.exe left.
- **TYPE-06:** U4 passed.

Flagged for /gsd-verify-work: F-91-1 (libVLC, about 1 to 2 s of black on a Use in place; the switch is not seamless; also for /gsd-debug), the failed-start loop on an unplayable theme (informational), and the `page volume applied level=0` write before the target level (informational). Where this SUMMARY differs from the orchestrator's reading: it adds the extra window of the K logs (the nine ERROR lines and the one `from_working_copy=false`), which the orchestrator's run record did not mention; the marks are the same.

## Task Commits

1. **Task 1: Prepare without running anything** - no commit (scratch under target/ only)
2. **Task 2: Ready gate** - no commit (the gate)
3. **Task 3: the run record, FEATURES and deferred-items** - `7bbc0944` (docs)

**Plan metadata:** the commit that adds this SUMMARY and the planning state files (docs: complete plan)

## Files Created/Modified

- `docs/FEATURES.md` - the sentence "04-91 (maintainer and unattended checks):" on the rows "Built-in property sets for web pages, mpv, VLC" and "Global volume", and the F-91-1 note on the Video row; the row Status columns were already the check mark
- `.planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md` - closed lines on the 04-75 Use gap and the 04-81 F6 entry; new entries F-91-1 and two informational observations

## Decisions Made

- The six requirements are listed as Complete (case 1); the libVLC black stretch is a finding for /gsd-debug and is not hidden: both FEATURES rows and deferred-items.md say the libVLC switch is in place but not seamless.

## Deviations from Plan

None - plan executed exactly as written. (Two additions inside the plan's scope: the scratch settings were generated with `--display-mode PerDisplay --assign` instead of a hand edit of DisplayAssignments, which writes the stable monitor id of DISPLAY1; and the Video row of FEATURES also carries the F-91-1 note, which the orchestrator asked for.)

## Issues Encountered

- F-91-1 (above). The maintainer's first K1 reply did not understand "very bright"; the orchestrator explained brightness +60 in Turkish and the two follow-up answers were recorded.
- The maintainer used the Portal beyond the K instructions, so the K logs hold an unplayable-theme failed-start loop and one extra engine change; both are read and recorded above, none touches a pass line.

## Known Stubs

None. No source file was changed in this plan.

## Line endings

`git ls-files --eol` before the edits: docs/FEATURES.md w/crlf (no final newline), deferred-items.md w/lf. The edits kept both (FEATURES is still 202 CRLF lines with no final newline; no `cargo fmt` ran, so no CRLF file needed restoring). STATE.md, ROADMAP.md and REQUIREMENTS.md are w/lf and are checked after the state updates.

## Next Phase Readiness

- Plan 91 is the last plan of the gap-closure round (04-84..04-91); /gsd-verify-work can re-verify Phase 4 against the six marks and the open findings above.

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-12-01*

## Self-Check: PASSED

- docs/FEATURES.md, deferred-items.md, target/gap-checks/k-logs/Service.2026-12-01.log, u1.log and u5-30.txt exist; commit 7bbc0944 is an ancestor of HEAD; FEATURES carries the 04-91 sentence (2 lines) and is still w/crlf; no sucrose, sucrose-portal or app_wallpaper process runs; `git rev-list --count` from the recorded base reads 1.
