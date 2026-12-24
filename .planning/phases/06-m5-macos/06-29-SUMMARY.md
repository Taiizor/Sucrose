---
phase: 06-m5-macos
plan: 29
subsystem: testing
tags: [macos, proof-table, real-mac-list, ci, docs, round-b]

requires:
  - phase: 06-m5-macos (06-09..06-28)
    provides: the macOS work of Round B, its runner tests and the records of its CI runs
provides:
  - 06-VALIDATION.md "Round B: requirement part × proof" (19 rows, each with a test and its real-Mac rows)
  - 06-REAL-MAC.md with 62 rows and an order for one sitting
  - CI run 51606664000, the green run of the final tree of Round B
affects: [Phase 6 Round C (engines), Round D, Round E, Round F, the real-Mac session]

actuals:
  tokens: 75000
  tasks: 2
  commits: 2
commits: 2
plan_head_before: bd6019bd1e1f081abb7931232d21d9146f6ec77d
plan_head_after: 57d524bf568971a5487699a796ef7ba56ba5c130

tech-stack:
  added: []
  patterns:
    - "A requirement table names a test or a printed line per part, and the rows of the real-Mac list for the rest"

key-files:
  created:
    - .planning/phases/06-m5-macos/06-29-SUMMARY.md
  modified:
    - .planning/phases/06-m5-macos/06-VALIDATION.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md
    - .planning/phases/06-m5-macos/deferred-items.md
    - docs/FEATURES.md
    - docs/MEASUREMENTS.md
    - docs/ARCHITECTURE.md
    - docs/DECISIONS.md

key-decisions:
  - "MAC-01 and MAC-04 stay Pending after Round B: all 15 parts of MAC-01 and 3 of the 4 parts of MAC-04 still have a 'real Mac only' row (06-CONTEXT D-01, D-38)"
  - "Round B closes on CI run 51606664000 (commit b003b900); push 5 needed no repeat"
  - "The dead login item on the Intel images stays open: 9 of 24 first registrations dead over six runs, none in the last one"

requirements-completed: []

coverage:
  - id: D1
    description: "Proof table: every part of MAC-01 and MAC-04 names an existing test or printed line, the CI run and its real-Mac rows"
    requirement: "MAC-01, MAC-04"
    verification:
      - kind: other
        ref: "Task 1 verify command of 06-29-PLAN.md (ok 19 rows 62 real-Mac facts; native Linux clippy of the workspace in the container)"
        status: pass
    human_judgment: false
  - id: D2
    description: "One run of the final tree is green on all ten jobs, with every Round B step and the six service tests on the three macOS images"
    requirement: "MAC-01, MAC-04"
    verification:
      - kind: e2e
        ref: "CI run 51606664000; Task 2 verify command of 06-29-PLAN.md over target/vlog/06-29-ci.txt"
        status: pass
    human_judgment: false
  - id: D3
    description: "FEATURES, ARCHITECTURE and D-075 to D-080 say what the records show"
    verification: []
    human_judgment: true
    rationale: "Whether a sentence matches its record is a reading; spot checks of the numbers were made against the job logs, no script checks every sentence"
  - id: D4
    description: "06-REAL-MAC.md holds every open fact of Rounds A and B once, with a step and an expected observation"
    verification:
      - kind: other
        ref: "Task 1 verify command: no double id or fact, no empty cell, the announced words present"
        status: pass
    human_judgment: true
    rationale: "The script finds doubles and empty cells, not a fact nobody announced"
  - id: D5
    description: "The maintainer looks at the pictures of the round"
    verification: []
    human_judgment: true
    rationale: "Asked by the orchestrator at the end of the round (plan backstop truth, D-01)"

duration: 68min
completed: 2026-12-24
status: complete
---

# Phase 6 Plan 29: Close of Round B Summary

**Round B is closed on one green CI run (51606664000): each part of MAC-01 and MAC-04 has a runner proof, and what no runner can show is a row of the real-Mac list; neither requirement is marked.**

## Performance

- **Duration:** 68 min, the wait for push 5 included
- **Started:** 2026-12-24T14:28:00Z
- **Completed:** 2026-12-24T15:36:21Z
- **Tasks:** 2
- **Files modified:** 7

## Accomplishments

- The table "Round B: requirement part × proof" in 06-VALIDATION.md, completed with run 51606664000.
- One run of the final tree green on all ten jobs; each macOS leg 4551 passed, 0 failed, 112 ignored over the whole log.
- The six service tests that play passed on macOS for the first time (`macos service tests: 6 of 6 passed, none skipped` on each image), as did the tray switch test through the running service.
- 06-REAL-MAC.md: 62 rows (RM-59 to RM-62 are new) and the order of one sitting.
- The docs follow the records; two gaps of `rust.yml` are recorded for Round C.

## Task Commits

1. **Task 1: the proof table and the docs pass** (tracer) - `b003b900` (docs)
2. **Task 2: push 5, the final run** - `57d524bf` (docs)

The tracer gate re-ran the Task 1 verify command (exit 0) before the checkpoint.

## Round B: requirement part × proof

| Requirement | Part | Proof (test) | CI run and images | Real Mac |
|-------------|------|--------------|-------------------|----------|
| MAC-01 | Desktop-level surface; it takes no clicks (D-27) | `a_video_theme_plays_on_the_macos_desktop`, `macos_main_thread: display checks passed` | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-07, RM-08, RM-09 |
| MAC-01 | Every monitor and hot-plug | `a_second_display_gets_its_own_renderer_and_loses_it` (the second display is a virtual one) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-06, RM-10, RM-17 |
| MAC-01 | DPI and Retina | `a_retina_display_gets_a_surface_at_its_backing_scale` (a virtual 2x display) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-05 |
| MAC-01 | Every Space (D-27) | `macos_main_thread: display checks passed` (a Space change the test posts; no runner had a second Space) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-59 |
| MAC-01 | Duplicate and Span over several monitors (D-52 item 1, D-075) | `span_shows_one_picture_over_two_displays`, `a_second_display_gets_its_own_renderer_and_loses_it` (Duplicate; the second display is a virtual one) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-27, RM-28 |
| MAC-01 | Fullscreen detection per monitor | `a_fullscreen_app_pauses_the_wallpaper_and_its_end_resumes_it`, `the_affected_monitor_scope_pauses_only_the_covered_display` (the native fullscreen part was not reached on macos-26-intel) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-18, RM-19, RM-23, RM-24, RM-25 |
| MAC-01 | Power state: battery, AC, Low Power Mode (D-19) | `the_power_state_of_this_mac_can_be_read`, `low_power_mode_is_the_battery_saver` (the runners have no battery; the second is a unit test) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-29 |
| MAC-01 | Power events: sleep and wake | `sleep_and_wake_map_to_the_power_events` (unit test), `macos_main_thread: notification checks passed` (notifications the test posts) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-21 |
| MAC-01 | Session events: lock, user switch, log out | `a_posted_lock_pauses_and_the_unlock_resumes` (a notification the test posts), `a_log_out_ends_now_and_any_other_quit_closes_first` (unit test) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-15, RM-20, RM-22 |
| MAC-01 | Screen saver | `the_screen_saver_pauses_the_wallpaper` (started and ended by the test) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-13, RM-16 |
| MAC-01 | Stay Awake | `an_assertion_is_listed_while_it_is_held_and_gone_after`, `stay_awake_holds_while_a_wallpaper_plays` (setting on and off through the running service; a rule pause is not in it) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-53 |
| MAC-01 | Picture of a Heavy pause | `a_heavy_pause_holds_the_picture_and_releases_it`, `macos_main_thread: held frame checks passed` | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-14, RM-61 |
| MAC-01 | Hide desktop icons (D-23, D-42) | `hidden_icons_come_back_on_toggle_quit_and_after_a_kill` | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-46 |
| MAC-01 | OS wallpaper, the lock screen picture among it (D-24, D-25, D-51) | `the_desktop_picture_is_set_and_comes_back_after_a_kill` (not run on macos-26-intel, whose image takes no desktop picture), `a_space_opened_later_gets_its_picture_back` (unit test) | 51606664000: macos-latest, macos-15-intel | real Mac only: RM-40, RM-41, RM-42, RM-43, RM-44, RM-45 |
| MAC-01 | GPU capability (D-16) | `the_metal_devices_are_listed_and_the_default_is_one_of_them`, `the_runner_has_no_gpu_choice`, `an_integrated_and_a_discrete_gpu_make_a_choice` (unit test) | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-60 |
| MAC-04 | Menu bar icon: menu, paused look, turned off; no Dock icon (D-31, D-32) | `macos_main_thread: tray checks passed`, `the_tray_follows_the_notification_area_switch_live` | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-47, RM-48, RM-49, RM-50, RM-51, RM-52 |
| MAC-04 | Start at login: the entry, a start by launchd, a real login (D-07, D-50) | `normal_startup_leaves_one_entry_and_no_second_sucrose`, `a_login_item_that_starts_nothing_gives_way_to_the_file` (the LaunchAgent fallback; the step "macOS login item that starts nothing (Round B)") | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-31, RM-35, RM-36, RM-37, RM-38, RM-39, RM-62 |
| MAC-04 | Data under the macOS config folder (D-36) | `opening_the_app_starts_one_service_and_the_portal` | 51606664000: macos-latest, macos-15-intel, macos-26-intel | not needed |
| MAC-04 | App bundle, one instance and reopen (D-33, D-35) | `opening_it_again_brings_the_portal_forward` | 51606664000: macos-latest, macos-15-intel, macos-26-intel | real Mac only: RM-33 |

## The five pushes of Round B (D-49)

| Push | Plan | Runs | Result |
|------|------|------|--------|
| 1 | 06-09 | 51208480858 ("macOS probe"), 51208480770 ("Rust") | probe green; no Rust file had changed |
| 2 | 06-13 | 51231648717, repeat 51236971579 | first red, repeat green |
| 3 | 06-17 | 51272336570, repeat 51282086036 | first red (save panel on macos-26-intel); repeat green on macOS, red on Windows i686 by a known load-sensitive test |
| 4 | 06-25 | 51362593716, repeats 51370611473 and 51390517975 | all three red; the last on the login item of the Intel images |
| 5 | 06-29 | 51606664000 | green on all ten jobs, first attempt, no repeat |

Between pushes 4 and 5 (not pushes of a plan): the debug runs 51416069991 (green) and 51434798707 (red by the `sucrose-http` upload test alone), and the maintainer's run 51462151886 (green).

## Push 5: what the logs show

Read from the three macOS job logs; record in `target/vlog/06-29-ci-51606664000.txt` (not committed).

- **Login item:** launchd started it for the ad hoc and the self-signed app on all three images; the forced fallback passed on all three. Over six runs: 9 of 24 first registrations dead on the Intel images, 0 of 12 on macos-latest. One green run is no cure.
- **Stay Awake through the service:** 0x0 before the video, 0x3 while it played with the setting on, 0x0 with a service started with the setting off.
- **Upload tests:** `upload_refuses_what_the_server_refuses` and `an_upload_that_stalls_for_more_than_five_seconds_still_gets_its_answer` ok on the three.
- **Not reached, as before:** native fullscreen on macos-26-intel; the desktop picture on macos-26-intel (the image takes none). The save panel showed on all three this time (macos-26-intel after 23 s).
- **Skipped on macOS, by reason:** the WebView2 tests, CEF tests and the built-in GIF test wait for Round C; the setup and Task Scheduler tests are Windows only; `macos_render` in the "Test" step is run by its own step.
- **Runner images:** the versions of 06-PROBE.md, so 06-PROBE.md has no new line.

## What each requirement still waits for

- **MAC-01** completes after the one real-Mac session behind Round F (D-01, D-38): RM-05, RM-06, RM-07, RM-08, RM-09, RM-10, RM-13, RM-14, RM-15, RM-16, RM-17, RM-18, RM-19, RM-20, RM-21, RM-22, RM-23, RM-24, RM-25, RM-27, RM-28, RM-29, RM-40, RM-41, RM-42, RM-43, RM-44, RM-45, RM-46, RM-53, RM-59, RM-60, RM-61.
- **MAC-04** completes in the same session: RM-31, RM-33, RM-35, RM-36, RM-37, RM-38, RM-39, RM-47, RM-48, RM-49, RM-50, RM-51, RM-52, RM-62.

REQUIREMENTS.md is unchanged. The ready-ids gate was not run, because it would have marked both.

## What Round C starts from

- **The held frame seam:** `DesktopSurface::hold_frame` and `release_frame` (`crates/sucrose-platform/src/os_macos/surface.rs`, `hold.rs`; a picture with less than 1 % of lit pixels is not held), and `Engine::held_frame_above` for an engine that shows its own held frame (`apps/sucrose/src/render/heavy.rs`).
- **The picture rectangle:** `Assignment.picture` and `ToRenderer::SetPicture` (D-075). An engine that sizes itself from the assignment's rectangle instead of the view of `DesktopSurface::native_handle` must use `picture`, and so must input forwarded to a page.
- **The bundle for CEF's helpers:** `cargo xtask app-bundle` (`xtask/src/app_bundle.rs`) lays out and signs `Sucrose.app` inside out; `Contents/Frameworks` holds libmpv only, so CEF and its helper bundles come with their plan.
- **Open for the first plan that touches `rust.yml`:** the two entries at the end of deferred-items.md.

## Files Created/Modified

- `.planning/phases/06-m5-macos/06-VALIDATION.md` - the proof table and the task map
- `.planning/phases/06-m5-macos/06-REAL-MAC.md` - RM-59 to RM-62, the login item count, the order of one sitting
- `.planning/phases/06-m5-macos/deferred-items.md` - statuses, the upload entry resolved, two new entries
- `docs/FEATURES.md` - the sentences listed below
- `docs/ARCHITECTURE.md` - platform table rows, the held frame note, the macOS data folder, the CI paragraph
- `docs/DECISIONS.md` - dated addenda to D-075, D-076, D-077, D-079 and D-080; no new number
- `docs/MEASUREMENTS.md` - "macOS Round B, final run (06-29)", CI runner, debug build

## FEATURES sentences reworded or added

- Monitor changes: "restarting the Finder was not run" became "what a Finder restart does to a playing wallpaper was not run" (06-25 restarted Finder, without a wallpaper).
- GPU preference: the Mac with two GPUs now names RM-60.
- Startup: run 51606664000, six runs, 0 of 12 on macos-latest, 9 of 24 on Intel; "last on macOS 15.8.3 in run 51434798707" became "last on both Intel images in run 51462151886, every item started in 51606664000".
- Stay awake: "the setting was not switched through the running service on macOS" became what run 51606664000 showed through the service; the Portal toggle and a rule pause stay untried.
- Tray: added what the switch test showed in run 51606664000.
- Logs and log bundle: added that the missing save panel does not happen in every run.

## Decisions Made

None beyond the plan. No new entry in docs/DECISIONS.md; D-080 is still the last one.

## Deviations from Plan

**1. [Rule 2 - Missing] Four real-Mac rows nobody had written**
- **Found during:** Task 1
- **Issue:** the table had no row to point at for a second Space; a Mac with two GPUs, the held frame of a Span part and the refusal from a disk image were open facts without one.
- **Fix:** RM-59 to RM-62.
- **Committed in:** `b003b900`

**2. [Rule 1 - Bug] Sentences of D-075, D-076 and D-077 had become false**
- **Issue:** "not proven yet: two displays on a runner" and "stays false until" no longer held.
- **Fix:** dated addenda (the entries are append-only).
- **Committed in:** `b003b900`

**3. Project rules:** gsd-tools ran with `bun`, not `node` (CLAUDE.md).

**Total deviations:** 2 auto-fixed, both documentation. No file under `crates/`, `apps/`, `xtask/` or `.github/` changed.

## Issues Encountered

None.

## Verification: what was run and what was only read

- **Run on Windows:** `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` (exit 0). `cargo test` was not run here: no code changed since the orchestrator's gate and push 5.
- **Run in the container:** `cargo clippy --workspace --all-targets --locked -- -D warnings` natively on Linux, rustc 1.100.1, as part of the Task 1 verify command.
- **Run:** both verify commands of the plan, exit 0.
- **Only read:** the CI job logs. The screenshots were looked at by the orchestrator, not by this executor. Nothing ran on a real Mac.
- No Sucrose app was started on this machine. `Cargo.lock` is unchanged.

## Maintainer's end-of-round answers

Asked by the orchestrator on 2026-12-24 after run 51606664000, answered by the maintainer the same day:

- **Pictures of the final run** (two displays, Span, the Portal and the menu bar icon on the three images, icons shown and hidden, the set picture; from the hosted images, not a real Mac): "Görüntüler tamam" (as expected).
- **The 32 new Turkish texts** (shown in three groups beside the English ones): "Türkçe tamam" three times, no change. Their review marks are cleared in `translation-review.yml`.

## Names later plans rely on

No name was renamed. New: the section "Round B: requirement part × proof" of 06-VALIDATION.md, the rows RM-59 to RM-62 and the section "Order of one sitting" of 06-REAL-MAC.md.

## Next

- Not proven by any runner: what 06-REAL-MAC.md lists.
- `/gsd-plan-phase 6`, "Add more plans", for Round C (engines).

## Known Stubs

None.

## User Setup Required

None.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-24*

## Self-Check: PASSED

The commits `b003b900` and `57d524bf` are ancestors of HEAD; the seven modified files and both record files exist.
