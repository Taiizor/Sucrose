---
gsd_state_version: "1.0"
current_phase: 06
current_phase_name: M5 — macOS
status: executing
stopped_at: Completed 06-75-PLAN.md
last_updated: "2027-01-02T12:11:47.493Z"
last_activity: 2027-01-02
last_activity_desc: The answers to the end-of-round question of Round D (D-68)
state_head: 564c16ba3fbb4a50d10fc273bc2660bebf2f1093
progress:
  total_phases: 8
  completed_phases: 5
  total_plans: 367
  completed_plans: 367
  percent: 75
---

# Project State

## Project Reference

See: .planning/PROJECT.md (updated 2026-12-17)

**Core value:** An existing user upgrades and loses nothing (themes, store, web wallpapers and their JavaScript API, settings migrated automatically) while the new app uses less memory and CPU than the C# one.
**Current focus:** Phase 06 — M5 — macOS

## Current Position

Phase: 06 (M5 — macOS) — Rounds A to D executed; Rounds E and F not planned yet
Plan: 75 of 75 planned plans done (Round A 06-01..06-08, Round B 06-09..06-29, Round C 06-30..06-51, Round D 06-52..06-75); Rounds E and F are planned one at a time (06-CONTEXT D-38)
Status: Round D executed and its end-of-round question answered (2027-01-02, 06-CONTEXT D-68); the privacy policy has its part about the Mac
Last activity: 2027-01-02 - Completed 06-75 (the proof table of Round D and its last run; push 7, CI run 53282671280, commit 564c16ba, green on all ten jobs); with it Round D is executed
Next step: the discussion and the planning of Round E (the packages and the update, MAC-05: `/gsd-discuss-phase 6`, then `/gsd-plan-phase 6`, for Round E alone). The leave to push of D-60 was for Round D; its seven pushes are used. MAC-03 stays Pending with MAC-01, MAC-02 and MAC-04 until the one real-Mac session after Round F. Phase verification, code review and phase completion run after Round F (D-38), so do not follow a mechanical `/gsd-verify-work 6` before that. The decision coverage gate lists 5 decisions without a plan (D-02, D-03, D-06: Round E; D-28, D-30: Round F) and MAC-05 and MAC-06 are later rounds: the approved deferral of D-38. For Round E: the uninstall also removes the WebKit folder (D-57 (3)). And the built-in player that gives up after 8 s while macOS's question about the microphone stands, before the first release (D-68 (4)). For Round F: the generated preview of a Video theme created in the Portal on macOS (D-63). The open Phase 5 follow-ups (before the first signed release, the unrouted findings) are listed under Blockers/Concerns.

Progress: [████████░░] 75%

## Performance Metrics

**Velocity:**
- Total plans completed: 292
- Average duration: -
- Total execution time: -

**By Phase:**

| Phase | Plans | Total | Avg/Plan |
|-------|-------|-------|----------|
| 1 | 0 | - | - |
| 02 | 29 | - | - |
| 03 | 50 | - | - |
| 04 | 91 | - | - |
| 5 | 122 | - | - |

*Updated after each plan completion*
**Per-Plan Metrics:**

| Plan | Duration | Tasks | Files |
|------|----------|-------|-------|
| Phase 02 P01 | 32 min | 3 tasks | 15 files |
| Phase 02 P02 | 4 min | 3 tasks | 9 files |
| Phase 02 P03 | 5 min | 1 tasks | 15 files |
| Phase 02 P04 | 7 min | 2 tasks | 13 files |
| Phase 02 P05 | 26 min | 3 tasks | 15 files |
| Phase 02 P06 | 5 min | 2 tasks | 20 files |
| Phase 02 P07 | 13 min | 2 tasks | 6 files |
| Phase 02 P08 | 25 min | 3 tasks | 12 files |
| Phase 02 P09 | 21 min | 2 tasks | 18 files |
| Phase 02 P10 | 14 min | 2 tasks | 12 files |
| Phase 02 P11 | 8 min | 2 tasks | 11 files |
| Phase 02 P12 | 14 min | 3 tasks | 14 files |
| Phase 02 P13 | 5 min | 2 tasks | 8 files |
| Phase 02 P14 | 9 min | 2 tasks | 13 files |
| Phase 02 P15 | 40 min | 3 tasks | 8 files |
| Phase 02 P16 | 15 min | 3 tasks | 7 files |
| Phase 02 P17 | 8 min | 2 tasks | 6 files |
| Phase 02 P18 | 6 min | 2 tasks | 8 files |
| Phase 02 P19 | 4 min | 3 tasks | 5 files |
| Phase 02 P20 | 8 min | 2 tasks | 3 files |
| Phase 02 P21 | 40 min | 3 tasks | 3 files |
| Phase 02 P22 | 12 min | 3 tasks | 2 files |
| Phase 02 P23 | 5 min | 2 tasks | 5 files |
| Phase 02 P24 | 7 min | 2 tasks | 2 files |
| Phase 02 P25 | 5 min | 2 tasks | 3 files |
| Phase 02 P26 | interactive spike | 3 tasks | 1 files |
| Phase 02 P27 | 4 min | 2 tasks | 2 files |
| Phase 02 P28 | 3 min | 2 tasks | 3 files |
| Phase 02 P29 | 10 min | 3 tasks | 1 files |
| Phase 03 P01 | 11 min | 2 tasks | 9 files |
| Phase 03 P02 | 10 min | 2 tasks | 42 files |
| Phase 03 P03 | 11 min | 2 tasks | 11 files |
| Phase 03 P04 | 8 min | 2 tasks | 11 files |
| Phase 03 P05 | 12 min | 2 tasks | 5 files |
| Phase 03 P06 | 11 min | 2 tasks | 11 files |
| Phase 03 P26 | 9 min | 2 tasks | 15 files |
| Phase 03 P07 | 9 min | 2 tasks | 7 files |
| Phase 03 P08 | 17 min | 2 tasks | 13 files |
| Phase 03 P09 | 15 min | 2 tasks | 7 files |
| Phase 03 P10 | 19 min | 2 tasks | 15 files |
| Phase 03 P11 | 60 min | 3 tasks | 2 files |
| Phase 03 P12 | 27 min | 2 tasks | 7 files |
| Phase 03 P13 | 17 min | 2 tasks | 7 files |
| Phase 03 P14 | 23 min | 2 tasks | 11 files |
| Phase 03 P15 | 13 min | 3 tasks | 13 files |
| Phase 03 P16 | 15 min | 2 tasks | 7 files |
| Phase 03 P17 | 19 min | 3 tasks | 15 files |
| Phase 03 P18 | 13 min | 3 tasks | 11 files |
| Phase 03 P19 | 11 min | 2 tasks | 6 files |
| Phase 03 P20 | 17 min | 3 tasks | 14 files |
| Phase 03 P21 | 24 min | 2 tasks | 17 files |
| Phase 03 P22 | 33 min | 2 tasks | 12 files |
| Phase 03 P23 | 21 min | 2 tasks | 19 files |
| Phase 03 P24 | 90 min | 3 tasks | 2 files |
| Phase 03 P25 | 6 min | 2 tasks | 4 files |
| Phase 03 P27 | 14 min | 2 tasks | 8 files |
| Phase 03 P30 | 6 min | 2 tasks | 3 files |
| Phase 03 P31 | 7 min | 3 tasks | 1 files |
| Phase 03 P34 | 7 min | 2 tasks | 2 files |
| Phase 03 P35 | 4 min | 2 tasks | 2 files |
| Phase 03 P29 | 7 min | 2 tasks | 3 files |
| Phase 03 P32 | 4 min | 2 tasks | 1 files |
| Phase 03 P36 | 13 min | 2 tasks | 3 files |
| Phase 03 P28 | 42 min | 3 tasks | 4 files |
| Phase 03 P33 | 13 min | 2 tasks | 7 files |
| Phase 03 P40 | 14 min | 2 tasks | 7 files |
| Phase 03 P37 | 60min | 3 tasks | 0 files |
| Phase 03 P38 | 25 min | 3 tasks | 0 files |
| Phase 03 P39 | 7 min | 3 tasks | 5 files |
| Phase 03 P41 | 12 min | 2 tasks | 3 files |
| Phase 03 P42 | 13 min | 2 tasks | 7 files |
| Phase 03 P43 | 40 min | 2 tasks | 0 files |
| Phase 03 P44 | 15 min | 1 tasks | 0 files |
| Phase 03 P45 | 11 min | 2 tasks | 9 files |
| Phase 03 P46 | 12 min | 3 tasks | 5 files |
| Phase 03 P47 | 25 min | 3 tasks | 2 files |
| Phase 03 P48 | 2 min | 2 tasks | 0 files |
| Phase 03 P49 | 2 min | 2 tasks | 0 files |
| Phase 03 P50 | 10 min | 1 tasks | 0 files |
| Phase 04 P01 | 32 min | 3 tasks | 18 files |
| Phase 04 P03 | 11 min | 2 tasks | 43 files |
| Phase 04 P02 | 21 min | 2 tasks | 14 files |
| Phase 04 P04 | 10 min | 2 tasks | 9 files |
| Phase 04 P05 | 19 min | 2 tasks | 17 files |
| Phase 04 P06 | 24 min | 2 tasks | 18 files |
| Phase 04 P07 | 18 min | 3 tasks | 15 files |
| Phase 04 P08 | 16 min | 2 tasks | 17 files |
| Phase 04 P09 | 22 min | 2 tasks | 18 files |
| Phase 04 P10 | 19 min | 2 tasks | 22 files |
| Phase 04 P11 | 31 min | 2 tasks | 12 files |
| Phase 04 P12 | 27 min | 3 tasks | 14 files |
| Phase 04 P13 | 29 min | 2 tasks | 21 files |
| Phase 04 P14 | 25 min | 2 tasks | 11 files |
| Phase 04 P15 | 21 min | 2 tasks | 14 files |
| Phase 04 P16 | 27 min | 2 tasks | 18 files |
| Phase 04 P17 | 17 min | 2 tasks | 20 files |
| Phase 04 P18 | 28 min | 3 tasks | 20 files |
| Phase 04 P19 | 20 min | 2 tasks | 20 files |
| Phase 04 P20 | 30 min | 3 tasks | 2 files |
| Phase 04 P21 | 30 min | 3 tasks | 2 files |
| Phase 04 P22 | 30 min | 2 tasks | 18 files |
| Phase 04 P23 | 14 min | 2 tasks | 8 files |
| Phase 04 P24 | 14 min | 2 tasks | 8 files |
| Phase 04 P25 | 15 min | 3 tasks | 11 files |
| Phase 04 P26 | 15 min | 2 tasks | 8 files |
| Phase 04 P27 | 9 min | 2 tasks | 5 files |
| Phase 04 P28 | 22 min | 2 tasks | 12 files |
| Phase 04 P29 | 26 min | 2 tasks | 13 files |
| Phase 04 P30 | 25 min | 2 tasks | 15 files |
| Phase 04 P31 | 11 min | 2 tasks | 7 files |
| Phase 04 P32 | 22 min | 2 tasks | 10 files |
| Phase 04 P33 | 21 min | 3 tasks | 14 files |
| Phase 04 P34 | 20 min | 2 tasks | 14 files |
| Phase 04 P35 | 19 min | 2 tasks | 17 files |
| Phase 04 P36 | 21 min | 2 tasks | 6 files |
| Phase 04 P37 | 35min | 3 tasks | 1 files |
| Phase 04 P38 | 75 min | 3 tasks | 3 files |
| Phase 04 P39 | 26 min | 3 tasks | 0 files |
| Phase 04 P40 | about 20 min (continuation) | 3 tasks | 9 files |
| Phase 04 P41 | 25 min | 3 tasks | 9 files |
| Phase 04 P42 | 17 min | 2 tasks | 10 files |
| Phase 04 P43 | 24 min | 3 tasks | 14 files |
| Phase 04 P44 | 18 min | 3 tasks | 13 files |
| Phase 04 P45 | 15 min | 2 tasks | 10 files |
| Phase 04 P46 | 22 min | 3 tasks | 13 files |
| Phase 04 P47 | 13 min | 2 tasks | 5 files |
| Phase 04 P48 | 29 min | 3 tasks | 22 files |
| Phase 04 P49 | 50 min | 2 tasks | 11 files |
| Phase 04 P50 | 15 min | 2 tasks | 12 files |
| Phase 04 P51 | 27 min | 2 tasks | 17 files |
| Phase 04 P52 | 26 min | 3 tasks | 12 files |
| Phase 04 P53 | 19 min | 2 tasks | 15 files |
| Phase 04 P54 | 11 min | 2 tasks | 7 files |
| Phase 04 P55 | 7 min | 2 tasks | 1 files |
| Phase 04 P56 | 42 min | 3 tasks | 1 files |
| Phase 04 P57 | 16 min | 3 tasks | 11 files |
| Phase 04 P58 | 21 min | 3 tasks | 13 files |
| Phase 04 P59 | 15 min | 3 tasks | 12 files |
| Phase 04 P60 | 12 min | 3 tasks | 11 files |
| Phase 04 P61 | 19 min | 3 tasks | 14 files |
| Phase 04 P62 | 13 min | 2 tasks | 9 files |
| Phase 04 P63 | 30 min | 3 tasks | 13 files |
| Phase 04 P64 | 17 min | 3 tasks | 12 files |
| Phase 04 P65 | 38 min | 3 tasks | 15 files |
| Phase 04 P66 | 11 min | 2 tasks | 8 files |
| Phase 04 P67 | 14 min | 3 tasks | 14 files |
| Phase 04 P68 | 19 min | 3 tasks | 15 files |
| Phase 04 P69 | 20 min | 3 tasks | 15 files |
| Phase 04 P70 | 13 min | 3 tasks | 8 files |
| Phase 04 P71 | about 76 min (maintainer run 21:57-22:47 and measurement 22:48-23:14 local, Task 1 earlier) | 3 tasks | 2 files |
| Phase 04 P72 | 29 min | 2 tasks | 17 files |
| Phase 4 P73 | 19 min | 2 tasks | 9 files |
| Phase 4 P74 | 25 min | 3 tasks | 13 files |
| Phase 4 P75 | 20 min | 2 tasks | 17 files |
| Phase 04 P76 | 37 min | 2 tasks | 15 files |
| Phase 4 P77 | 39 min | 3 tasks | 13 files |
| Phase 4 P78 | 24 min | 2 tasks | 18 files |
| Phase 4 P79 | 41 min | 3 tasks | 14 files |
| Phase 4 P80 | 17 min | 3 tasks | 9 files |
| Phase 4 P81 | 2h 30m | 3 tasks | 4 files |
| Phase 04 P82 | 28 min | 3 tasks | 9 files |
| Phase 04 P83 | 40 min | 3 tasks | 4 files |
| Phase 04 P84 | 7 min | 2 tasks | 5 files |
| Phase 04 P85 | 14 min | 2 tasks | 9 files |
| Phase 04 P86 | 16 min | 3 tasks | 12 files |
| Phase 04 P87 | 10 min | 3 tasks | 10 files |
| Phase 04 P88 | 5 min | 2 tasks | 7 files |
| Phase 04 P89 | 18 min | 3 tasks | 14 files |
| Phase 04 P90 | 3 min | 2 tasks | 8 files |
| Phase 04 P91 | 32 min | 3 tasks | 2 files |
| Phase 05 P01 | 23 min | 2 tasks | 35 files |
| Phase 05 P02 | 26min | 2 tasks | 20 files |
| Phase 05 P03 | 30min | 2 tasks | 20 files |
| Phase 05 P04 | 27 min | 2 tasks | 14 files |
| Phase 05 P05 | 14 min | 2 tasks | 15 files |
| Phase 05 P06 | 32 min | 3 tasks | 42 files |
| Phase 05 P07 | 19 min | 2 tasks | 13 files |
| Phase 05 P08 | 31 min | 2 tasks | 16 files |
| Phase 05 P09 | 20 min | 2 tasks | 17 files |
| Phase 05 P10 | 23min | 2 tasks | 37 files |
| Phase 05 P11 | 85min | 2 tasks | 19 files |
| Phase 05 P12 | 60min | 2 tasks | 17 files |
| Phase 05 P13 | 17 min | 2 tasks | 38 files |
| Phase 05 P14 | 19 min | 2 tasks | 18 files |
| Phase 05 P15 | 19 min | 2 tasks | 16 files |
| Phase 05 P16 | 24 min | 2 tasks | 16 files |
| Phase 05 P17 | 16 min | 2 tasks | 16 files |
| Phase 05 P18 | 37 min | 3 tasks | 5 files |
| Phase 05 P19 | unmeasured | 2 tasks | 16 files |
| Phase 05 P20 | n/a (checkpoint plan) | 3 tasks | 3 files |
| Phase 05 P21 | 85 min | 3 tasks | 13 files |
| Phase 05 P22 | 24 min | 2 tasks | 15 files |
| Phase 05 P23 | 28 min | 2 tasks | 48 files |
| Phase 05 P24 | 26 min | 2 tasks | 20 files |
| Phase 05 P25 | 25 min | 2 tasks | 18 files |
| Phase 05 P26 | 21 min | 2 tasks | 11 files |
| Phase 05 P27 | 16 min | 2 tasks | 13 files |
| Phase 05 P28 | 12 min | 2 tasks | 7 files |
| Phase 05 P29 | 24 min | 2 tasks | 16 files |
| Phase 05 P30 | 13 min | 2 tasks | 7 files |
| Phase 05 P31 | 7 min | 2 tasks | 13 files |
| Phase 05 P32 | 6 min | 2 tasks | 14 files |
| Phase 05 P33 | 35 min | 3 tasks | 3 files |
| Phase 05 P34 | 22 min | 3 tasks | 9 files |
| Phase 05 P35 | 10 min | 2 tasks | 9 files |
| Phase 05 P36 | 10 min | 3 tasks | 9 files |
| Phase 05 P37 | 17 min | 3 tasks | 2 files |
| Phase 05 P38 | 31 min | 3 tasks | 39 files |
| Phase 05 P39 | 22 min | 2 tasks | 39 files |
| Phase 05 P40 | 38 min | 2 tasks | 11 files |
| Phase 05 P41 | 20 min | 2 tasks | 38 files |
| Phase 05 P42 | 20 min | 3 tasks | 16 files |
| Phase 05 P43 | 20 min | 2 tasks | 10 files |
| Phase 05 P44 | 27 min | 2 tasks | 17 files |
| Phase 05 P45 | 22 min | 2 tasks | 13 files |
| Phase 05 P46 | 31 min | 2 tasks | 15 files |
| Phase 05 P47 | 27 min | 2 tasks | 42 files |
| Phase 05 P48 | 22 min | 2 tasks | 40 files |
| Phase 05 P49 | 28 min | 2 tasks | 43 files |
| Phase 05 P50 | 22 min | 2 tasks | 10 files |
| Phase 05 P51 | 41 min | 3 tasks | 9 files |
| Phase 05 P52 | 13 min | 2 tasks | 13 files |
| Phase 05 P53 | 14 min | 2 tasks | 14 files |
| Phase 05 P54 | 85 min | 3 tasks | 5 files |
| Phase 05 P55 | 20 min | 2 tasks | 17 files |
| Phase 05 P56 | 23 min | 3 tasks | 12 files |
| Phase 05 P57 | 12 min | 2 tasks | 9 files |
| Phase 05 P58 | 25 min | 2 tasks | 18 files |
| Phase 05 P59 | 20 min | 2 tasks | 15 files |
| Phase 05 P60 | 24 min | 2 tasks | 21 files |
| Phase 05 P61 | 39 min | 2 tasks | 43 files |
| Phase 05 P62 | 26 min | 2 tasks | 17 files |
| Phase 05 P63 | 18 min | 2 tasks | 7 files |
| Phase 05 P64 | 19 min | 2 tasks | 10 files |
| Phase 05 P65 | 22 min | 2 tasks | 37 files |
| Phase 05 P66 | 22 min | 2 tasks | 40 files |
| Phase 05 P67 | 20 min | 2 tasks | 7 files |
| Phase 05 P68 | 26 min | 2 tasks | 10 files |
| Phase 5 P69 | 21 min | 2 tasks | 37 files |
| Phase 05 P70 | 17 min | 2 tasks | 7 files |
| Phase 05 P71 | 11 min | 2 tasks | 14 files |
| Phase 05 P72 | 15 min | 2 tasks | 14 files |
| Phase 5 P73 | 14 min | 2 tasks | 14 files |
| Phase 05 P74 | 14 min | 2 tasks | 15 files |
| Phase 05 P75 | 80 min | 3 tasks | 3 files |
| Phase 05 P76 | 12 min | 2 tasks | 16 files |
| Phase 05 P77 | 9 min | 2 tasks | 8 files |
| Phase 05 P78 | 12 min | 2 tasks | 11 files |
| Phase 05 P79 | 15 min | 2 tasks | 13 files |
| Phase 05 P80 | 30 min | 2 tasks | 16 files |
| Phase 05 P81 | 30 min | 2 tasks | 42 files |
| Phase 05 P82 | 22 min | 2 tasks | 8 files |
| Phase 05 P83 | 21 min | 2 tasks | 9 files |
| Phase 05 P84 | 18 min | 2 tasks | 18 files |
| Phase 05 P85 | 20 min | 2 tasks | 12 files |
| Phase 05 P86 | 19 min | 2 tasks | 14 files |
| Phase 05 P87 | 29 min | 2 tasks | 18 files |
| Phase 05 P88 | 28 min | 2 tasks | 42 files |
| Phase 05 P89 | 18 min | 2 tasks | 15 files |
| Phase 05 P90 | 26 min | 2 tasks | 16 files |
| Phase 05 P91 | 16 min | 2 tasks | 14 files |
| Phase 05 P92 | 29 min | 3 tasks | 13 files |
| Phase 05 P93 | 48 min | 2 tasks | 9 files |
| Phase 05 P94 | 17 min | 2 tasks | 14 files |
| Phase 05 P95 | 34 min | 2 tasks | 14 files |
| Phase 05 P96 | 14 min | 2 tasks | 14 files |
| Phase 05 P97 | 11 min | 2 tasks | 14 files |
| Phase 05 P98 | 290 min | 3 tasks | 7 files |
| Phase 05 P99 | 85 min | 3 tasks | 6 files |
| Phase 05 P100 | 4 min | 2 tasks | 3 files |
| Phase 05 P101 | 15 min | 2 tasks | 7 files |
| Phase 05 P102 | 9 min | 3 tasks | 5 files |
| Phase 05 P103 | 14 min | 3 tasks | 5 files |
| Phase 05 P104 | 9 min | 2 tasks | 8 files |
| Phase 05 P105 | 4 min | 2 tasks | 7 files |
| Phase 05 P106 | 17 min | 3 tasks | 0 files |
| Phase 05 P107 | 20 min | 2 tasks | 6 files |
| Phase 05 P108 | 28 min | 2 tasks | 0 files |
| Phase 05 P109 | 26 min | 3 tasks | 14 files |
| Phase 05 P110 | 29 min | 2 tasks | 13 files |
| Phase 05 P111 | 38 min | 2 tasks | 12 files |
| Phase 05 P112 | 31 min | 3 tasks | 16 files |
| Phase 05 P113 | 28 min | 3 tasks | 15 files |
| Phase 05 P114 | 51 min | 4 tasks | 5 files |
| Phase 05 P115 | 30 min | 2 tasks | 16 files |
| Phase 05 P116 | 30 min | 2 tasks | 15 files |
| Phase 05 P117 | 40 min | 2 tasks | 37 files |
| Phase 05 P118 | 9 min | 2 tasks | 6 files |
| Phase 05 P119 | 15 min | 2 tasks | 14 files |
| Phase 05 P120 | 12 min | 2 tasks | 14 files |
| Phase 05 P121 | 22 min | 2 tasks | 4 files |
| Phase 05 P122 | 2 sessions (gate 2026-12-17 02:19Z; run 12:13-13:00Z) | 5 tasks | 3 files |
| Phase 06 P01 | 53 min | 3 tasks | 6 files |
| Phase 06 P02 | 29 min | 3 tasks | 8 files |
| Phase 06 P03 | 19 min | 2 tasks | 10 files |
| Phase 06 P04 | 19 min | 2 tasks | 6 files |
| Phase 06 P05 | 19 min | 2 tasks | 11 files |
| Phase 06 P06 | 16 min | 2 tasks | 9 files |
| Phase 06 P07 | 32min | 3 tasks | 11 files |
| Phase 06 P08 | 2h 24min | 3 tasks | 13 files |
| Phase 06 P09 | 36 min | 3 tasks | 5 files |
| Phase 06 P10 | 22 min | 2 tasks | 11 files |
| Phase 06 P11 | 19min | 2 tasks | 11 files |
| Phase 06 P12 | 11min | 2 tasks | 9 files |
| Phase 06 P13 | 2h 9m | 3 tasks | 21 files |
| Phase 06 P14 | 15 min | 2 tasks | 19 files |
| Phase 06 P15 | 23 min | 2 tasks | 18 files |
| Phase 06 P16 | 16min | 2 tasks | 13 files |
| Phase 6 P17 | 2h 25m | 3 tasks | 28 files |
| Phase 06 P18 | 18 min | 2 tasks | 13 files |
| Phase 06 P19 | 28 min | 2 tasks | 15 files |
| Phase 06 P20 | 70min | 2 tasks | 25 files |
| Phase 06 P21 | 24 min | 2 tasks | 12 files |
| Phase 06 P22 | 16 min | 2 tasks | 15 files |
| Phase 06 P23 | 22 min | 2 tasks | 16 files |
| Phase 06 P24 | 36 min | 2 tasks | 14 files |
| Phase 06 P25 | 3h 57m | 3 tasks | 27 files |
| Phase 06 P26 | 16 min | 2 tasks | 7 files |
| Phase 06 P27 | 11 min | 2 tasks | 13 files |
| Phase 06 P28 | 10 min | 2 tasks | 14 files |
| Phase 06 P29 | 68 min | 2 tasks | 7 files |
| Phase 06 P30 | 22 min | 2 tasks | 8 files |
| Phase 06 P31 | 157 min | 3 tasks | 8 files |
| Phase 06 P32 | 14 min | 2 tasks | 11 files |
| Phase 06 P33 | 40 min | 3 tasks | 15 files |
| Phase 06 P34 | 8 min | 2 tasks | 3 files |
| Phase 06 P35 | 28 min | 2 tasks | 14 files |
| Phase 06 P36 | 22 min | 2 tasks | 12 files |
| Phase 06 P37 | 2h 9min | 3 tasks | 26 files |
| Phase 06 P38 | 33 min | 2 tasks | 19 files |
| Phase 06 P39 | 27min | 2 tasks | 10 files |
| Phase 06 P40 | 22 min | 2 tasks | 12 files |
| Phase 06 P41 | 3h 36min | 3 tasks | 24 files |
| Phase 06 P42 | 43min | 2 tasks | 12 files |
| Phase 06 P43 | 22 min | 2 tasks | 15 files |
| Phase 06 P44 | 26 min | 2 tasks | 16 files |
| Phase 06 P45 | 25 min | 2 tasks | 10 files |
| Phase 06 P46 | 5h 23m | 2 tasks | 26 files |
| Phase 06 P47 | 25min | 2 tasks | 13 files |
| Phase 06 P49 | 43 min | 2 tasks | 13 files |
| Phase 06 P50 | 26 min | 2 tasks | 14 files |
| Phase 06 P48 | 9h 16m | 3 tasks | 30 files |
| Phase 06 P51 | 3h 45min | 2 tasks | 12 files |
| Phase 06 P52 | 20 min | 2 tasks | 2 files |
| Phase 06 P53 | 8 min | 3 tasks | 3 files |
| Phase 06 P54 | 104 min | 2 tasks | 4 files |
| Phase 06 P55 | 23 min | 2 tasks | 14 files |
| Phase 06 P56 | 31 min | 3 tasks | 15 files |
| Phase 06 P57 | 30 min | 3 tasks | 15 files |
| Phase 06 P59 | 28 min | 2 tasks | 14 files |
| Phase 06 P60 | 38 min | 2 tasks | 15 files |
| Phase 06 P61 | 45 min | 2 tasks | 15 files |
| Phase 06 P58 | 4h 50min | 3 tasks | 14 files |
| Phase 06 P63 | 16 min | 2 tasks | 11 files |
| Phase 06 P62 | 5 d, waiting for push 3 | 3 tasks | 26 files |
| Phase 06 P64 | 40min | 3 tasks | 14 files |
| Phase 06 P65 | 20 min | 2 tasks | 17 files |
| Phase 06 P66 | 390 min, three CI runs | 3 tasks | 21 files |
| Phase 06 P67 | 25min | 2 tasks | 19 files |
| Phase 06 P68 | 30 min | 2 tasks | 17 files |
| Phase 06 P69 | three CI runs | 3 tasks | 33 files |
| Phase 06 P70 | 25 min | 2 tasks | 12 files |
| Phase 06 P71 | 35 min | 2 tasks | 16 files |
| Phase 06 P73 | 2 h 20 min | 2 tasks | 14 files |
| Phase 06 P74 | 1 h 40 min | 2 tasks | 15 files |
| Phase 06 P72 | 3 CI runs | 3 tasks | 30 files |
| Phase 06 P75 | 3 CI runs | 2 tasks | 18 files |

## Accumulated Context

### Decisions

Decisions are logged in PROJECT.md Key Decisions and, authoritatively, in `docs/DECISIONS.md` (append-only, D-001 … D-050).
Recent decisions affecting current work:

- [Roadmap]: Exactly 8 phases, Phase N = milestone M(N-1); no decimal phases (maintainer decision)
- [Roadmap]: Requirements not placed by the milestone checklists were assigned so each phase is a usable slice: library browsing and the Portal shell in Phase 3; engine detection and choice, playback and sound rules, web API fixtures and the theme-folder path check in Phase 4; theme-card actions, drag and drop, full settings pages and tray, startup modes, desktop options, logs and backup, TLS, archives and store format in Phase 5
- [Phase 02]: 02-01: libmpv loader searches the exe folder, then absolute PATH entries only (D-018 narrowed against DLL planting; plan 02 records it in D-028)
- [Phase 02]: 02-01: sys.rs bindings are generated once in the rust Docker image (clang + libclang-dev), committed, and the xtask bindgen feature keeps libclang off CI
- [Phase 02]: 02-01: vulkan-1.dll is a normal (not delay-load) import of libmpv-2.dll; a PC without the Vulkan loader gets LoadError::LoadFailed
- [Phase 02]: D-028: engine binaries ship inside the Sucrose package (supersedes D-005); libmpv pins stay on the upstream release for now, GPL-2.0-or-later build signed off
- [Phase 02]: 02-03: locked or empty legacy setting files are retried 3 times (50 ms) before defaults, since the C# writer truncates in place
- [Phase 02]: 02-03: SucroseInfo keeps AppVersion as raw JSON and ignores unknown fields until plan 08 types and round-trips it
- [Phase 02]: 02-04: legacy numbers outside a range are clamped (volume 250 gives 100, -5 gives 0); wrong types and unknown enum names give the legacy default; ScreenArea reads names only
- [Phase 02]: 02-05: a second pipe on the same name fails with PermissionDenied on Windows (A7); bind maps it and AddrInUse to AlreadyRunning, and the owner SID is validated before it enters the SDDL text
- [Phase 02]: Surface attach strategy B (layered child of Progman under SHELLDLL_DefView) is composited on Windows 10.0.26300.9974; layout is classified from the window tree only
- [Phase 02]: Plan 09 must refresh the desktop after the renderer ends: a force-killed renderer left the black surface area unrepainted
- [Phase 02]: Plan 07: Raised/LayeredChild surface composites a libmpv d3d11 video child as-is on Windows 10.0.26300; renderer exit code 2 = libmpv missing, 4 = other engine start failure
- [Phase 02]: 02-08: D-029 version scheme YY.M.D+R, first value 26.11.22+1 (maintainer choice); CARGO_PKG_VERSION keeps the +R suffix (A16 tested)
- [Phase 02]: 02-08: an unmappable Cargo version makes app_version() the lowest version so themes are refused loudly
- [Phase 02]: 02-09: ToService::Playing appended next to Failed so the tooltip says playing only once the renderer plays
- [Phase 02]: 02-09: Quit waits 2 s in total on a worker thread, then kills survivors; refresh_desktop re-applies the wallpaper after the renderers exit
- [Phase 02]: 02-10: renderer restarts are bounded by RestartBudget (3 crashes per 60 s per monitor, 0.5/1/2 s backoff, surface-lost cap 5 per 60 s); shutdown kills survivors through the job object
- [Phase 02]: 02-11: embedding and hardening mpv options are applied after the user's uMpvPlayer.config, and the shader cache is always redirected to Cache/mpv-shaders, so a user config cannot weaken hardening or write into the C# folder
- [Phase 02]: 02-12: timers are changed through the LoopTimers handle (EventLoop::timers) because EventLoop::run consumes the loop; plans 13 and 14 use it inside handlers
- [Phase 02]: 02-12: TaskbarCreated restarts are acted on at most 5 per 60 s; a lost surface inside the 30 s window is not a crash, a closed renderer is respawned once per slot
- [Phase 02]: 02-13: the fullscreen predicate compares against full monitor rectangles (not surface areas), recovery undoes the action on the monitors it was done to, and a closed slot is respawned only after its old renderer's exit event
- [Phase 02]: 02-14: ToService::Clock appended after Playing (wire index 3); position jumps come from playback-restart events, not an observed time-pos, to keep the event thread idle
- [Phase 02]: 02-14: followers correct through Follower (nudge once, return to master speed inside a frame, seeks 2 s apart); the master restores speed 1.0 when promoted
- [Phase 02]: 02-15: GPU memory also reads GPU Process Memory Shared Usage because Dedicated Usage is 0 on the integrated GPU; Rust renderer GPU 3D engine 93.7% vs C# MpvPlayer 16.5% flagged for Phase 2 verification
- [Phase 02]: 02-16: the 500 ms restart delay after TaskbarCreated stays; the attach waits up to 10 s for the wallpaper WorkerW and a WinEvent order guard keeps the surface above it
- [Phase 02]: 02-17: default_gpu_adapter reads the adapter back from a default D3D11 device (IDXGIDevice::GetAdapter); the EnumAdapters1 order is never taken as the adapter in use
- [Phase 02]: 02-18: Engine.json GraphicPreference is read as a legacy enum (names and 0..2); the service writes UserGpuPreferences for sucrose.exe before the first renderer, only when a wallpaper job exists
- [Phase 02]: D-030: sticky master clock; a renderer counts only after its first frame; departs from the 02-CONTEXT primary-monitor rule
- [Phase 02]: 02-20: follower integral gain 0.1 with a closing-drift guard (planner's 0.03 overshoots the one-frame band in simulation)
- [Phase 02]: 02-21: GPU adapter evidence for measure is the per-pid typeperf LUID with the largest summed utilization; --row refuses a cross-adapter or adapter-less pair
- [Phase 02]: 02-22: mpv deband=yes and profile=low-latency kept for parity; same-GPU R = 1.02 (Rust 16.4 % vs C# 16.1 % on RTX 3050)
- [Phase 02]: 02-23: a PartlyHidden or Hidden placement verdict never fails an attach or a move; the renderer attaches, keeps playing and logs
- [Phase 02]: 02-24: the location watch is a second WinEvent hook filtered to the thread of the parent's root; the 02-16 order guard is unchanged
- [Phase 02]: 02-25: replace_all re-places every surviving surface after each applied display change; diff stays for the initial start; the master election runs only when monitors changed
- [Phase 02]: G-02-7 after 02-26: wait for explorer and accept the gap; sign-off 'wait' (maintainer's verbatim reply); class (c) not seen, no watch fix
- [Phase 02]: 02-27: a report of an unassigned slot (monitor removed or renderer closed by the fullscreen rule) is dropped even while the renderer is connected, through SlotState.assigned from Fleet::slot_assigned (WR-19)
- [Phase 02]: D-031: wait for explorer after a display change, no fallback window; G-02-7 stays open as an accepted limitation
- [Phase 02]: 02-29: final M1 build row is Rust-only because --row refused the C# pair after a reboot (LUIDs differ); same-GPU C# reference stays the first 2026-11-23 row
- [Phase 03]: Settings live in Setting/Sucrose.json (D-01, D-032): versioned, atomic temp+sync_all+rename, .bak outside the *.json glob, service is the only writer
- [Phase 03]: Default library location is stored as an empty string meaning the legacy default folder; invalid values read as legacy defaults section by section
- [Phase 03]: 03-02: a folder that cannot be read is Unreadable and outranks every other corrupt reason; PathEscapes outranks a missing file, so a transient error never reads as corrupt
- [Phase 03]: 03-02: SucroseInfo Type names parse in any letter case (Newtonsoft), settings enum names stay case-sensitive
- [Phase 03]: 03-03: legacy keys reworded for the bin are left out of legacy.en.yml (REPLACED_KEYS) and defined in sucrose.en.yml, so no key lives in two locale files
- [Phase 03]: 03-03: a locale file with only comments makes every rust-i18n lookup return the key; tr_count_with fills extra placeholders such as the bin name
- [Phase 03]: BackdropType Auto migrates to theme mode System plus Mica whatever ThemeType says; nothing stored gives System plus None (D-21)
- [Phase 03]: synth-library refuses an --out inside the real Sucrose data folder even with --force
- [Phase 03]: synth-library marker is written first as incomplete and finished only after the scan self-check, so an interrupted run is repeatable and never up to date
- [Phase 03]: Synthetic pool sizes are hit by construction (JPEG quality search, GIF frame count) and copied round-robin into theme folders
- [Phase 03]: D-033: one endpoint for service, renderers and Portal, routed by the first message; one registered Portal; endpoint name carries a hash of SUCROSE_DATA_DIR
- [Phase 03]: A Portal connection is identified by a service-assigned connection id, never by the pid it claims
- [Phase 03]: [03-26] Engine choices are validated against the allowed engine set of their wallpaper type; storage and ping type names stay non-empty strings; Backgroundog runtime keys, stale names and Cycling.PassingTime are never fields
- [Phase 03]: 03-07: SettingsHost without a store keeps legacy settings in memory and refuses every change with the not-saved text
- [Phase 03]: 03-08: the Portal says PortalHello before opening its window and waits up to 2 s for the first event, so a second Portal exits with 0 on AlreadyOpen without a window; a connection that broke before Welcome does not reset the 3 reconnect attempts
- [Phase 03]: Use checks a library move, then the fullscreen rule, then the gate, then idempotence: a refused Use never changes Library.Selected
- [Phase 03]: The Use transition is LoadSource (loadfile replace in the running renderers); USE_TRANSITION switches to Restart, already built on the fullscreen rule's close-and-want-back path, if plan 11 sees a black frame
- [Phase 03]: Library thumbnails: bucket-wide square box, never enlarged, DCT-scaled JPEG; bucket from the scale factor; only the first 64 cards of a page are queued
- [Phase 03]: Portal asset source composes the default component icons with icon_assets! for the icons pages add
- [Phase 03]: D-26 confirmed: Use between Video themes keeps UseTransition::LoadSource (no restart, no hybrid memory-threshold restart); maintainer checked ten switches on 2026-11-24
- [Phase 03]: 03-12: every non-Applied UseOutcome shows the Use-failed toast; keyboard Use rides on GPUI click-on-Enter/Space; error toasts self-time 8 s
- [Phase 03]: 03-13: modules go through start_module; MemoryModule remembers the last Portal connection so a failed sampler start is logged once per Portal
- [Phase 03]: Plan 03-14: the legacy pagination bar is composed from Buttons and an Input (gpui-component Pagination has no jump field or nine-slot scheme); the search box limit of 20 characters is an Input validator; an emptied search box applies at once, typed text after 500 ms
- [Phase 03]: 03-15: the registered Portal is focused only after a second sucrose or Portal passed on the foreground right; a just-spawned Portal counts as connected for the exit rule for 10 s
- [Phase 03]: 03-16: tray-icon and muda event handlers are set-once per process, so the tray installs them once and routes through a static wiring (a rebuilt tray works)
- [Phase 03]: 03-16: after the 2 s grace the Portal counts as gone whatever the outcome; only the sibling sucrose-portal executable is ever ended
- [Phase 03]: 03-17: the background image is decoded at the smallest size that covers the window (never enlarged, long edge 2560), so UniformToFill is not upscaled
- [Phase 03]: 03-17: a stored backdrop the OS cannot show is applied as Opaque and never rewritten; Capabilities.window_backdrop is read once with RtlGetVersion (build 22621)
- [Phase 03]: Plan 18: status bar and About show the legacy four-component version text; the tray hint dialog has Escape and backdrop presses off for its whole life (the dialog layer fixes them at open)
- [Phase 03]: Plan 18: quote hides below 900 px and copyright below 1000 px; Premium address lives in header.rs, other links in dialogs/mod.rs as https constants
- [Phase 03]: 03-19: a capped preview GIF loops the frames decoded so far; zero or tiny delays play at 100 ms; failed previews are remembered until the next rescan
- [Phase 03]: Settings pages show only broadcast values; Escape leaves settings only when no dialog is open and no field holds the keyboard
- [Phase 03]: Library maintenance: an existing showcase folder is recorded without being written to; names are recorded only after a successful copy
- [Phase 03]: Corrupt themes go to the OS bin through sucrose_platform::move_to_trash (trash 5.4.0, path-free errors); the service re-scans and trusts no list from the Portal
- [Phase 03]: 03-22: With Move off the destination may hold files (legacy rule); the empty-folder check applies only when the themes move along
- [Phase 03]: 03-22: Library.Location is written only after the worker verified the content; the old copy is removed after the write, and a failed write rolls the content back
- [Phase 03]: 03-22: The MoveLibrary answer is sent when the whole move is over (wallpaper restarted), so the old folder is gone when the Portal hears Moved
- [Phase 03]: 03-22: Renderers close through RuleClosed and a 4 s timer ends survivors, so library_moving cannot stay true
- [Phase 03]: 03-22: The Portal applies the new library location from the destination it sent; no SettingChange exists for it
- [Phase 03]: D-034: Sucrose's own start entry is Sucrose.Service (Run value), dev.sucrose.Sucrose (LaunchAgent), sucrose.desktop (XDG); the C# entry is only detected
- [Phase 03]: 03-23: a startup setting that cannot be saved takes the entry change back; the C# entry lookup runs on a worker thread only when the General page opens
- [Phase 03]: 03-24: both D-25 Portal scenarios must be repeated after the hover-preview defect (card.rs:282-283, mod.rs:541-562) is fixed; scenario 2 round windows are skewed, only first-page, peak and final are valid
- [Phase 03]: 03-25: UI-07 is not marked complete; the synthetic 500-theme library fails the D-25 rule (working set 131 MB first page, 269 MB final against 181 MB) and is reported as a gap
- [Phase 03]: 03-27: every Portal image release goes through atlas::release_image(s), deferred with App::defer, because App::drop_image with no window misses the window being updated
- [Phase 03]: 03-27: GPUI test support comes from a gpui-pre dev-dependency (workspace key gpui), since gpui-kit test-support cannot resolve against the locked wgpu
- [Phase 03]: 03-30: an unreadable Sucrose.json or backup makes Store::open fail with StoreError::Io (host runs in no-save mode); only Missing or Corrupt files lead to a restore or migration
- [Phase 03]: 03-31: a settled monitor snapshot during a library move is kept (latest wins) and applied by Fleet::finish_move after the job names the new library; respawn_closed waits for the move's end
- [Phase 03]: 03-34: a load_source's new start is the first playback restart after the FILE_LOADED of its own request (SourceSwitch, generation read at START_FILE), not the next restart
- [Phase 03]: Plan 03-35: after a failed startup enable/disable call set_startup settles RunStartup by the OS-reported entry state; the Task Manager flag removal is best effort
- [Phase 03]: 03-29: one shared pixel-area limit (MAX_PIXELS = 32 Mi pixels) beside MAX_SIDE, checked by thumbs::check_dimensions right after into_dimensions in the thumbnail, background and preview paths
- [Phase 03]: 03-32: the Quit path exits through the common end-of-pass check (quit_done plus may_exit), so one rule holds every quitting exit while a library move runs; a move that ends while quitting starts no renderer
- [Phase 03]: 03-36: a page-log round starts when the Portal leaves page 1 and ends at the first page-1 event after the last page; at least 20 s of idle after the last round end are required
- [Phase 03]: 03-36: the sampler treats a closed Portal as a normal end (ended_by portal-exit); only the page-log summary accepts such a series
- [Phase 03]: 03-28: fix the missing element id on the card preview img() instead of overriding the OS reduced-motion preference; behavior difference recorded in docs/FEATURES.md
- [Phase 03]: 03-33: Connection::disconnect ends a connection for every handle (DisconnectNamedPipe in sucrose-platform); PortalRegistry::send ends the link it drops; every ended Portal connection re-checks the exit rule (WR-04)
- [Phase 03]: [03-40] Attribution verdict order: not recorded first, then within the cap (48 MiB), then the part that is at least half of the private growth, else unattributed
- [Phase 03]: 03-39: both D-25 reruns pass the rule as written; atlas release (03-27) confirmed as the source of the 500-theme growth; real-library round-3 attribution 'unattributed' recorded as a caveat
- [Phase 03]: 03-41: the Root fill is transparent only while a backdrop shows; theme tokens stay opaque, one deferral applies it after open_window mounts the Root
- [Phase 03]: 03-42: thumbnails follow the scroll position (rows in view plus one row ahead); the cache never evicts a wanted thumbnail and keeps its 64 / 48 MiB caps otherwise
- [Phase 03]: 03-43: maintainer check found Mica/Tabbed backdrop and the library scrollbar still failing; recorded as leads, UI-01/UI-02/LIB-04/LIB-06 left open for gap closure
- [Phase 03]: 03-44: the maintainer skipped the D-25 scenario 2 rerun (UAT test 10 stays open); no measurement taken, UI-07 not marked Complete
- [Phase 03]: 03-45: Sucrose sets the DWM system backdrop type itself through Platform::set_window_backdrop and applies Opaque before every changed GPUI appearance (theme::appearance_steps), because gpui-pre-windows never clears Acrylic or the DWM type (WR-14)
- [Phase 03]: 03-46: library scrollbar is a sibling overlay of the scroll area on the grid's own ScrollHandle (vertical_scrollbar on the scrolled element moves with the cards); visible_rows clamps the offset and settles on the painted geometry through Window::on_next_frame with exact raw-read comparison
- [Phase 03]: 03-47: frame_extension not-needed, backdrop_next closed, backdrop_confirmed yes - Mica, Tabbed, Acrylic and None confirmed by eye in Dark and Light; grid scrollbar and WR-16 confirmed in both OS modes
- [Phase 03]: 03-50: maintainer skipped the D-25 scenario 2 rerun on the final thumbnail and scrollbar path (reply: skip); no measurement, UI-07 stays open
- [Phase 03]: UAT tests 10/11 (verify-work, 2026-11-25): D-25 scenario 2 on the final thumbnail and scrollbar path passes (working set final 163 against 168 MB, round 3 end 177 against 184; private 155 against 161, 170 against 175); UI-07 Complete, phase 03 closed
- [Phase 04]: Planned in five rounds along the D-31 slices (maintainer decision 2026-11-26, after the planner returned PHASE SPLIT RECOMMENDED; no decimal phases). Round A = slice 1 = plans 04-01..04-21. Coverage gate override, approved with that choice: the 29 requirements and 20 CONTEXT decisions of slices 2-8 are deferred to Rounds B-E, not dropped; every Round A requirement and decision is covered. Phase verification runs only after Round E has executed.
- [Phase 04]: Research open questions resolved with the recommended options (2026-11-26): D-32 CEF delay-load with a sucrose-cef.exe fallback, D-33 first web instance per engine keeps the persistent profile, D-34 sucrose-sysinfo unsafe-allowed, D-35 web data in <data_dir>/Web, D-36 process-event spike with a bounded 2 s ToolHelp fallback
- [Phase 04]: D-32 holds: libcef.dll is delay-loaded into sucrose.exe, the service and mpv renderers run without it; no sucrose-cef.exe fallback
- [Phase 04]: CEF on Windows x86 is left out of the cef cfg: the i686 Rust target was not installed, so it could not be built (A3); 04-12 reports CEF unsupported on x86
- [Phase 04]: 04-03: ordered JSON objects are read through a map visitor into Vec pairs; unknown control types keep their raw object, unknown keys survive a write
- [Phase 04]: 04-03: dropdown valuetext is computed from items and value as in the legacy model; Control::to_json_value gives the legacy page form (empty text, null help)
- [Phase 04]: D-036: CEF is built against the pinned dist and delay-loaded; CEF subprocesses are sucrose.exe, no sucrose-cef.exe fallback
- [Phase 04]: A CEF renderer answers LoadSource by navigating its browser; Use between a Video and a Web theme restarts the renderers (UseDecision::Restart)
- [Phase 04]: 04-04: choose_engine tries CEF before WebView2 wherever a web engine stands in; a configured engine outside the type's allowed list counts as the type's default; Choice.fell_back_from is also set when no engine is available
- [Phase 04]: 04-05: EngineClock and Engine carry what the renderer really calls (wait_event, start_failure, loop_gen, set_audio, name); the pause level travels in PlaybackSettings.pause
- [Phase 04]: 04-05: the service offers CEF through its static availability report only for Web themes, so a video configured for CEF keeps mpv until generated pages exist
- [Phase 04]: 04-05: CefEngine.load_source is Unsupported; a Use that involves a Web theme starts a new renderer
- [Phase 04]: 04-06: Reject gains TooLong and BadUtf8 and ResolvedFile carries its root index; a link out of one root is Outside unless a later root serves the name from inside itself
- [Phase 04]: 04-06: the CEF scheme handler is registered in CefHost::start between initialize and browser creation, so the first navigation already goes through the virtual origin
- [Phase 04]: CEF 156 has no ignore_certificate_errors settings field; the browser process appends Chromium ignore-certificate-errors only when Allow invalid certificates is on (D-037)
- [Phase 04]: A failed profile acquisition leaves a CEF renderer on in-memory caches with a warning instead of failing the wallpaper (D-038)
- [Phase 04]: 04-08: sucrose-ipc depends on sucrose-engine-web for the Switch type; an empty CefArguments/WebArguments means the legacy defaults at job creation; Sucrose's switch wins over the user's same-name switch; debugging port sums below 1024 are refused
- [Phase 04]: Plan 04-09: serde_json preserve_order is enabled workspace-wide so control objects keep the legacy key order (indexmap already locked)
- [Phase 04]: Plan 04-09: non-data compatible calls run in the legacy code order (js::LEGACY_RUN_ORDER), not the engines.md table order of CompatibleKey::ALL; plans 10 and 11 should push data keys in the same order
- [Phase 04]: Plan 04-09: Portal.ThemeMode System is sent as the legacy ThemeType name Dark until the OS app theme is read
- [Phase 04]: Plan 04-09: a CEF page that finishes loading while paused is paused again after its calls
- [Phase 04]: D-039: sucrose-sysinfo is an unsafe-allowed provider crate (D-34)
- [Phase 04]: The data hub exists only while a running page needs data and never reads PerformanceCounter (D-24 behaviour change)
- [Phase 04]: Bios and Motherboard are asked for every 10th tick (sampler caches the WMI read) so a page that starts later gets them within a second
- [Phase 04]: CoresMin and CoresMax keep the legacy per-core-loop quirk; the legacy behaviour is kept and recorded in FEATURES
- [Phase 04]: Processor State is true only when the WMI static read worked, as in the legacy code; a failing source gives the legacy default with State false and one log line, retried after 60 s
- [Phase 04]: 04-12: EngineReport.availability_for adds the build rule that CEF plays Web themes only until its generated GIF/video pages exist
- [Phase 04]: 04-12: a type no engine can play is refused with UseRefusal::NoEngine (appended) and the configured engine's repair hint
- [Phase 04]: EngineReportView carries supported and offered so the Portal never decides which types play or which engines exist (04-13)
- [Phase 04]: A Portal card waits for the engine report: with none it is Disabled(Unavailable) (04-13)
- [Phase 04]: A saved engine that cannot be used now leaves the running wallpaper as it is; the setting is kept (D-11, 04-13)
- [Phase 04]: 04-14: Loop and Shuffle Mode apply live through appended SetLoop/SetShuffle renderer messages and also update the job and shared assignments; Hardware Acceleration and interaction settings are read at the next wallpaper start
- [Phase 04]: 04-15: the Warehouse snooze fields hold the quiet-until time (C# DateTime.Now.AddDays(1)); SnoozeFallback writes now plus 24 h as UTC with an offset and notify is false only while it is ahead
- [Phase 04]: 04-15: the row alert names the running fallback, else the first installed engine the report offers for the type
- [Phase 04]: Plan 04-16: a restart rebuilds the job from the saved settings and hands the engine and web options to every slot's assignment, so restarted renderers read the new certificate switch, switches and hardware acceleration
- [Phase 04]: Plan 04-16: the service owns the CEF switch rules and storage; GetArguments answers an empty stored dictionary with the legacy defaults, so an empty list cannot be stored as no switches; limits 64 switches, 64-byte names, 512-byte values keep the answer inside one IPC frame
- [Phase 04]: 04-17: the renderer confirms Open DevTools with an appended ToService::DevToolsOpened(bool); the service answers the Portal on it or after 5 s as failed
- [Phase 04]: 04-17: the Portal enables Open DevTools by web engine; the service refuses wallpapers that are not Web, Url or YouTube (a Video on a web engine ends in the error toast)
- [Phase 04]: 04-18: the Microsoft root policy runs with the application-root flag; revocation soft-fails only when no source answers; a Cancelled stage ends a stopped install
- [Phase 04]: Keys follow the per-monitor cursor rule like the mouse: only the renderer whose rectangle holds the cursor forwards keystrokes
- [Phase 04]: The legacy key lParam is kept exactly, extended-key bit always set; the OnlyKeyboard focus click is an InputEvent::FocusClick made by the renderer
- [Phase 04]: Forwarded positions are relative to the renderer rectangle; InputEvent Debug never shows which key it was (T-04-45)
- [Phase 04]: 04-20: Complete rule case 2: step 1 failed and steps 5, 6, 8 were skipped, so requirements-completed is empty and no requirement is marked Complete; the Shut Down Windows dialog defect is a blocker for /gsd-debug
- [Phase 04]: 04-21: M3 CEF row records Rust alone because --row refused the pair (no Rust GPU adapter, G-02-6); C# CefSharp numbers in the paragraph; Rust RAM lower and CPU higher recorded as found, not tuned
- [Phase 04]: Round B planned (2026-11-26): 04-22..04-38 for D-31 slices 2 and 3 (WebView2; built-in GIF/APNG/WebP, generated pages, URL, YouTube), threat IDs T-04-50..T-04-81. Maintainer decisions: add plans and leave Round A unchanged; the final checkpoint 04-37 reruns the failed or skipped 04-20 steps on CEF and WebView2 and can mark TYPE-03, ENG-07, WAPI-01, WAPI-02, WAPI-04 and FMT-07; the open 04-20 defects go to /gsd-debug and are its precondition; step B6 (two monitors with DISPLAY9) is a required ENG-02 proof.
- [Phase 04]: Round B coverage gate override (approved deferral, 04-CONTEXT D-31): the 21 requirements of Rounds C–E (TYPE-06, ENG-04, ENG-05, DESK-02..04, PLAY-02..04, PERF-01..04, PERF-06..09, PROP-01..04) and their 16 CONTEXT decisions (D-01, D-03, D-05, D-07, D-08, D-18..D-21, D-23, D-25, D-27..D-30, D-36) are deferred to their round, not dropped; every Round B requirement is covered.
- [Phase 04]: Round B re-check planned (2026-11-28): 04-39 (wave 38, after 04-38) re-runs the 04-37 steps that failed or were not checked after the 04-37 debug batch and quick batch 261127-uor, plus the D-040 storage eye check and fast WebView2 switching (maintainer choices); threat IDs T-04-82..T-04-87. It can mark TYPE-03, TYPE-04, TYPE-05, ENG-02, ENG-03, WAPI-05, WAPI-06 and WAPI-08; its "Requirement parts per engine" table names the proof of every requirement part on CEF and WebView2. Coverage gate override as for Round B (approved deferral, 04-CONTEXT D-31): the same 21 Round C–E requirements and 16 decisions stay deferred to their round. Plan checker: 9 passes (the haiku checker found a new item at each full pass; the maintainer chose "fix and check" each time); the final pass had 0 blockers and 0 warnings.
- [Phase 04]: Round C planned (2026-11-28): 04-40..04-56 (waves 39..55) for D-31 slices 4 and 5 (display modes and per-monitor wallpapers with Display Preferences; the properties editor), threat IDs T-04-88..T-04-124. Maintainer decisions: add plans and leave 04-01..04-39 unchanged; D-08 confirmed (`Engine.DisplayAssignments` of `{MonitorId, DeviceName, Theme}`, monitorDevicePath with the GDI name as fallback, an EDID second key only if the 04-40 spike needs it); measurement unattended inside the final checkpoint 04-56 (no separate maintainer measurement plan, no C# comparison). 04-56 can mark DESK-03, DESK-04 and PROP-01..04; DESK-02, DESK-05 and PROP-05 are partial in Round C and complete in Round E. Planned decision entries: D-042 (per-monitor assignments) and D-043 (web pages and the built-in GIF follow a shared time base kept by the service; mpv keeps D-030). Plan checker: 1 pass, 0 blockers, 0 warnings, 3 info (the haiku checker said it checked structure and coverage, not every task action line by line).
- [Phase 04]: Round C coverage gate override (approved deferral, 04-CONTEXT D-31): the 14 requirements of Rounds D and E (TYPE-06, ENG-04, ENG-05, PLAY-02..04, PERF-01..04, PERF-06..09) and their 7 CONTEXT decisions (D-23, D-25, D-27..D-30, D-36) are deferred to their round, not dropped; every Round C requirement is covered.
- [Phase 04]: Round D planned (2026-11-29): 04-57..04-71 (waves 56..70) for D-31 slice 6 (performance and sound rules), threat IDs T-04-125..T-04-154. Maintainer decisions: add plans and leave 04-01..04-56 unchanged; web mutes use the engine's per-page mute and the 0..100 level stays on audio sessions (closes the open 04-51 decision); the WebView2 VP9 software decode is a separate /gsd-debug; measurement unattended inside 04-71; manual checks include sleep, a user switch, unplugging the charger and battery saver, and a remote tool or VM app; D-25 amended (each condition counts its polls on its own); the legacy Virtual list stays whole (vmms/vmwp included); a Heavy pause with no captured frame stays at Light. 04-71 can mark PERF-01..04, PERF-06..09 and WAPI-03; PLAY-01..05 are partial and complete in Round E. Planned decision entries: D-044 (Heavy pause releases engine resources and keeps the last picture), D-045 (every web mute is a per-page mute). Plan checker: 2 passes; pass 1 had 0 blockers, 1 warning (the Heavy fallback, accepted by the maintainer), 2 info; pass 2 had 0 blockers, 1 advisory warning (all 15 plans are estimated at 105k-145k tokens against the 100k budget, low confidence; the maintainer chose to proceed), 1 info. The haiku checker said in pass 1 that it did not read every task action in full.
- [Phase 04]: Round D coverage gate override (approved deferral, 04-CONTEXT D-31): TYPE-06, ENG-04 and ENG-05 and the CONTEXT decisions D-28..D-30 are deferred to Round E, not dropped; every Round D requirement and decision is covered.
- [Phase 04]: 04-22: WebView2 answers the virtual origin through sucrose_engine_web::serve::plan (shared with CEF); a Range request gets the whole file and 200 until 04-23
- [Phase 04]: 04-22: the WebView2 page gets no host object and no message channel; environment creation retries once after 2 s with a 30 s capped message pump
- [Phase 04]: 04-23: a WebView2 range body is a memory stream of at most 4 MiB (serve::MAX_RANGE_BODY) whose Content-Range names the bytes sent; whole files stream from disk
- [Phase 04]: 04-24: PageState owns data snapshot JSON parsing (store_data); CEF keeps its own State only for coalesced mouse moves
- [Phase 04]: 04-24: WebView2 runs page calls inside NavigationCompleted before the loaded hook, so DataWanted follows the page and its calls as on CEF
- [Phase 04]: 04-25: the WebView2 browser arguments are planned in sucrose-engine-web (plan_webview2_command_line, browser_arguments) and the legacy key table is shared as sucrose_engine_web::keys; DevTools stay enabled but closed unless asked (D-13)
- [Phase 04]: 04-26: WebArguments reuses the CEF switch validation and is stored in the legacy Engine.WebArguments list; one ArgumentsEditor per web engine routed by engine
- [Phase 04]: 04-27: installable() is architecture-aware: runtime and VC++ hints are installable only where the prerequisite has a download address on this processor
- [Phase 04]: 04-28: default render device change noticed by polling the device id once a second, not IMMNotificationClient (needs a direct windows-core dependency, T-04-SC)
- [Phase 04]: 04-28: the audio capture feeds silence by elapsed time so bars fall to 0 on a device that plays nothing; a running silent capture publishes 128 zeros
- [Phase 04]: 04-29: GSMTC change handlers only signal the media worker; the worker reads and updates the record (WinRT reads block, so they stay off thread-pool callbacks)
- [Phase 04]: 04-29: a chunk set that did not fit a renderer's queue is offered again as a new blob id; art over the 2 MiB BLOB_MAX is replaced by an empty ThumbnailString (04-37 to decide whether to raise the cap)
- [Phase 04]: 04-30: the built-in GIF renderer opens its Animation on the decode thread (image's frame iterator is not Send); start waits for the first frame so a damaged file is a start failure
- [Phase 04]: 04-30: decide_use loads in place only between two mpv wallpapers; every other engine change restarts the renderers (UseInput.running_engine replaces running_kind)
- [Phase 04]: 04-31: the built-in GIF decoder is stretch-aware (Within, Cover, Crop) so None shows the centre at 1:1 and UniformToFill does not upscale a fitted frame; a mode change needing another preparation re-opens the decoder at the shown frame
- [Phase 04]: 04-31: the third D2DERR_RECREATE_TARGET in a row switches the built-in GIF renderer to a GDI StretchDIBits presenter (a success in between resets the count); the GDI path is only unit-tested (assumption A15)
- [Phase 04]: 04-32: the frame delay rule is the legacy one for GIF, APNG and WebP (0 ms plays at 100 ms, other delays as given); a one-frame file is sent as Message::Still, shown once with no frame timer
- [Phase 04]: 04-33: property_calls_of clamps slider values to their bounds while a theme's own file is passed as is; the generated pages' volume control uses Property.Localization.Volume keys with an English PropertyLocalization table
- [Phase 04]: 04-33: GifContent.html keeps the legacy gifuct-js bundle (MIT, Matt Way) with its notice added; the legacy page shipped it without one, maintainer to confirm
- [Phase 04]: 04-34: the theme source is a typed ThemeSource (file or address); Url and YouTube Sources pass an http/https-only address gate
- [Phase 04]: 04-34: only consecutive mouse moves are coalesced (MoveSlot); web pages take input by page kind (Web and Url yes, generated Gif and Video no)
- [Phase 04]: 04-35: The YouTube page's SucroseStretchMode is a no-op (the player fills the surface; legacy YouTube is not stretched), so the engines' stretch path stays uniform for every generated page
- [Phase 04]: 04-35: referer_for fills only a missing Referer for https youtube.com and youtube-nocookie.com hosts (subdomains included) with the virtual origin and never replaces one; CEF returns a request handler only for those hosts
- [Phase 04]: 04-35: the YouTube page keeps the engine volume at 0 until the first SucroseVolume call and applies the product with the property volume once the player is ready (a pause before ready is applied on ready too)
- [Phase 04]: 04-36: Gif select order follows the legacy allowed list (Built-in, WebView2, CEF, mpv, libVLC), as the Video row does, not the plan prose order
- [Phase 04]: 04-36: a stored VexanaLive shows as the single Built-in choice (XavierLive); VexanaLive is never a second list entry
- [Phase 04]: 04-37: Complete rule applied per requirement; TYPE-02, ENG-07, WAPI-01, WAPI-02, WAPI-04, FMT-07, WAPI-09 and WAPI-10 marked, TYPE-03, TYPE-04, TYPE-05, ENG-02, ENG-03, WAPI-05, WAPI-06 and WAPI-08 stay open (defects D1-D8 recorded)
- [Phase 04]: 04-37: D9 (D-33) design finding, with two monitors the first renderer to start takes the persistent web profile so the primary monitor can run ephemeral; proposal to prefer the primary monitor awaits the maintainer
- [Phase 04]: 04-37 D9 decided by the maintainer (2026-11-27): with several monitors the persistent web profile goes to the primary monitor (amends 04-CONTEXT D-33); build it together with the D10 fix (slot-1 profile folder still locked after a quick switch, os error 32)
- [Phase 04]: 04-29 album art over the 2 MiB blob cap: re-encode (downscale) the art so it fits under BLOB_MAX, do not raise the cap (maintainer left the choice to the orchestrator; low resource use, the page only shows a thumbnail)
- [Phase 04]: 04-33 GIF decoder bundle in GifContent.html (gifuct-js + jsBinarySchemaParser, MIT upstream, notice added): license reading confirmed by the maintainer (2026-11-27)
- [Phase 04]: 04-38: M3 WebView2 row is Rust-only because --row refused the pair (GPU adapter sets differ, G-02-6); C# numbers are in the paragraph; the tool was not changed
- [Phase 04]: 04-38: built-in GIF renderer uses less RAM than Rust/C# mpv but more CPU and GPU time; recorded as found, flagged for /gsd-verify-work, not tuned
- [Phase 04]: 04-39: Complete rule case 1 for TYPE-04, WAPI-05, WAPI-06, WAPI-08; case 2 for TYPE-03 and ENG-03 (Farm Weather Cycles never Used on CEF) and TYPE-05 and ENG-02 (P1a-WV2 run 1 measured a FAIL: start index 17 with Shuffle Mode off); reruns passing does not undo the FAIL. Addendum 2026-11-28 04:37: Farm Weather Cycles Used on CEF, maintainer "ok", page loaded 200 on both renderers, GPU exits 0, so TYPE-03 and ENG-03 are Complete as well (rule case 1). Addendum 2 (2026-11-28): after the debug fixes 62ec2f49 (playlist first start waits for setShuffle; P1a-WV2 10/10 at index 0) and f5d57b98 (BROWSER_EXIT_WAIT 1.5 s; 72 closes, no WARN), the maintainer chose to mark TYPE-05 and ENG-02 Complete on the machine proofs without a new eye check (rule case 1). C2/F3 (a Web theme appears on both monitors 0.7 to 2.4 s after a switch on WebView2) accepted by the maintainer 2026-11-28 ("C2 kabul"), no fix planned
- [Phase 04]: 04-40: device path stable across replug: yes (DISPLAY9 MTT1337 id unchanged after a projection switch and a Device Manager disable/enable); 04-41 keeps monitorDevicePath as the monitor id, no EDID second key needed
- [Phase 04]: D-042: Engine.DisplayAssignments remembers per-monitor wallpapers by the stable monitor id; renderers are grouped by theme (one clock and one sound per theme)
- [Phase 04]: 04-42: RuntimeState.selected is the theme on the target monitor in Per display; Remove Wallpaper(None) in Span and Duplicate clears Library.Selected; display view texts are cut at 128 bytes
- [Phase 04]: D-043: renderers of one theme on several monitors share a service-kept epoch (Assignment.time_base, ToRenderer::TimeBase); the built-in GIF renderer follows it at loop wraps, mpv keeps the D-030 clock
- [Phase 04]: Span is one pseudo-monitor span:all over the union of display bounds or work areas; a Display Mode change diffs target lists and loads or restarts only the renderers whose theme changes
- [Phase 04]: 04-44: the CEF time base shim is registered through DevTools Page.addScriptToEvaluateOnNewDocument (in-process browser host, browser made on about:blank first); WebView2 uses AddScriptToExecuteOnDocumentCreated
- [Phase 04]: 04-44: only endless CSS animations are aligned to the epoch after load, and Date is never shimmed
- [Phase 04]: 04-45: Screen Layout is applied through the snapshot path with no deferral under a fullscreen rule; only SetRect results and a closed slot's stored rectangle is updated
- [Phase 04]: 04-45: a stretch every job already has is not sent again (guard in Fleet::apply_live)
- [Phase 04]: 04-46: Display Preferences shows only what the service broadcast; a radio shows the asked mode as Applying until the broadcast and reverts on Rejected (placement toast)
- [Phase 04]: 04-46: a focused tile or row handles the dialog's Confirm action itself, so Enter selects instead of confirming and closing the dialog
- [Phase 04]: 04-47: a badge counts only for a connected monitor whose renderer runs the theme; the placement mode comes from the stored settings (LibrarySettings.display_screen_type), so no protocol version changes
- [Phase 04]: 04-48: the service takes only the value of a property change (type, bounds, texts stay the working copy's); the working copy is written atomically at most every 300 ms and on editor close; the D-20 import runs once on a worker into a staging folder
- [Phase 04]: 04-48 spike: the editor window opens at the taskbar corner of the Portal's monitor; GPUI places the client origin half an invisible frame (4 px) above the request for a window with an app-drawn title bar, corrected from the second window on
- [Phase 04]: 04-49: Assignment.properties is set only when the working copy file exists when the assignment is made; the C# property caches are imported before the first wallpaper starts
- [Phase 04]: 04-50: mpv set values are applied through PropertyApplier; the set's volume and mute combine with the wallpaper volume (round(global x set / 100), 0 while muted); refused mpv properties (file, code and channel names, with list suffixes and options/ paths, plus engine-owned aid and wid) are never set
- [Phase 04]: 04-50: a dropdown on mpv sets its index when the chosen item's text is a number (legacy SetPropertyLong), else the lower-cased text
- [Phase 04]: 04-51: the Sucrose set (muted, volume) of URL and Web-without-file pages is applied to the renderer's own audio sessions, never told to the page; a follower is muted whatever page it shows
- [Phase 04]: 04-51: Windows remembers a session's volume per executable, so the renderer gives its sessions full volume back when a set returns to 100 or the renderer ends; a killed renderer leaves the last level (flagged for verify-work)
- [Phase 04]: 04-52: the culture fallback follows the legacy Localization.Convert (chosen culture, then the first table, then the control's own text); the service lists a filedropdown's files in the document it serves and never writes them to the working copy; a button press is passed on without a write
- [Phase 04]: 04-53: Refresh Interface is OpenProperties read again from the working copy; Restore Default and Delete Copy write the source bytes and read them back
- [Phase 04]: 04-53: GPUI's native picker has no file filter, so the service refuses a file the control's filter does not accept (File Not Accepted dialog)
- [Phase 04]: 04-55: --portal-steady refuses a non-release series but only warns on an incomplete one; --rust-row runs are joined with ' / '
- [Phase 04]: 04-56: DESK-03, DESK-04 and PROP-01..04 Complete on the Round C check; the editor closed after use is 152 MB working set above never opened (outside the 10 MB bound), recorded as found and flagged for /gsd-verify-work, nothing tuned
- [Phase 04]: 04-57: fullscreen::Rule is removed; FullScreen is a RuleCondition of the performance governor, which is armed only while PerformanceCounter is on and a rule is not Resume
- [Phase 04]: PortalSettings keeps the PerformanceView boxed so PortalEvent::Welcome stays small (clippy large_enum_variant)
- [Phase 04]: Governor::set_rules became reconfigure; an idle governor removes itself after its last rule recovered, and the counter off releases at once through Governor::release
- [Phase 04]: A rejected performance value answers with its own sentence (unknown unit, ping host, adapter name); the generic not-saved text stays for a host that cannot write
- [Phase 04]: 04-59: event-only rule sets (lock, sleep, user switch, log out) run no governor timer; GovernorInputs::sync is the single owner of the timer and the session and power notifications, and the session state is read once when the notifications go on
- [Phase 04]: D-36: Win32_ProcessStartTrace is denied (0x80041003) on a non-elevated session, so the process watcher takes a ToolHelp snapshot every 2 s, only while Remote or Virtual is armed
- [Phase 04]: 04-61: the signal worker publishes processor and graphics loads as unread-or-percent; the tick that opens a PDH sampler reports no load, and the service resolves the graphics adapter (stored, else first non-software, saved) only when the stored name or the armed state changes
- [Phase 04]: 04-62: the Battery rule compares the GetSystemPowerStatus percent and battery saver comes from the system status flag (not the WMI EstimatedChargeRemaining and the EnergySaverState registry value of the C# app); recorded in FEATURES
- [Phase 04]: 04-63: the pinger is dropped without joining its thread, so a rule change never waits for an echo in progress
- [Phase 04]: 04-63: the Network Interface object is looked up by counter index 510, because PdhEnumObjectItemsW needs the localized name
- [Phase 04]: 04-63: Network group number texts use the invariant culture (the C# text followed the Windows culture); the first listed adapter is the legacy default and can be an idle one
- [Phase 04]: 04-64: Storage Read is the bytes read and Write the bytes written; the C# payload swapped the two (recorded in FEATURES, flagged for 04-71)
- [Phase 04]: 04-64: an oversized data batch goes to a renderer as one message per group; a single group above one IPC frame is dropped with one warning
- [Phase 04]: 04-65: a Heavy pause is two steps for every engine: Light, a PrintWindow copy held by the desktop surface, then the engine releases; no release without a frame (D-044)
- [Phase 04]: 04-65: the Heavy call into the engine runs on its own thread and every pause or resume holds one gate with a pause number, so a resume waits for a running Heavy step and a late Heavy step is dropped
- [Phase 04]: 04-65: mpv resumes with loadfile start=<position> and clears start at the first playback restart because loop-file returns to the start option
- [Phase 04]: 04-66: the Heavy pause order of both web engines lives in sucrose_engine_web::pause::PauseState; the held picture is the 04-65 PrintWindow copy on CEF and WebView2 (frame 1.0), no engine snapshot needed
- [Phase 04]: D-045: every web mute (follower, muted set, set volume 0, global volume 0) is the engine's own per-page mute (CEF SetAudioMuted, WebView2 IsMuted); no audio session is ever muted
- [Phase 04]: 04-67: the audio controller owns a web engine's volume; a theme page is told the volume the user hears so VolumeLevel follows it, a generated page keeps the global volume and its own audio flag
- [Phase 04]: 04-68: the saved Engine Volume stays in the jobs and the fleet holds what the sound rules silence, so exactly 0 reaches the renderers while a rule holds and the user's volume returns when it lets go
- [Phase 04]: Performance page: the battery icon follows the broadcast threshold in four Lucide steps, adapter popups are 420 px wide so long names show whole (04-69)
- [Phase 04]: 04-70: the rule condition travels inside DisabledReason::Paused and Closed, so the Use tooltip, the banner and the tray name the same condition
- [Phase 04]: 04-70: no rule banner when the service reports a rule without a condition; the Portal never guesses a name
- [Phase 04]: 04-70: the Engine Volume slider sends once on release; a drag only repaints the icon and the readout
- [Phase 04]: 04-71: PERF-04, PERF-06, PERF-07, PERF-09 and WAPI-03 Complete; PERF-01 (H1 black gap on mpv, H3 black CEF page after Heavy resume), PERF-02 (S7, S8 not checked), PERF-03 (S5 not checked) and PERF-08 (S4 battery saver never fires) stay open and go to /gsd-debug and /gsd-verify-work. Addendum (2026-11-30): after the debug fix 7c9018ed the maintainer re-checked S4 on the fixed build on AC and on battery, both passed, so PERF-08 is Complete (rule case 1). Addendum (2026-11-30): after the debug fixes db946390 (H1) and 518d0a9d plus 7ccd28b5 (H3) the maintainer re-checked H1 and H3 on the fixed builds, both passed, so PERF-01 is Complete (rule case 1)
- [Phase 04]: libVLC pins record the package license GPL-2.0-or-later (COPYING.txt is the GPL v2 text; libvlc and libvlccore are LGPL-2.1-or-later)
- [Phase 04]: libVLC first frame = first MediaPlayerVout with a video output count above 0 or first TimeChanged above 0; libvlc_new scans plugins every start (no plugins.dat in the archive)
- [Phase 4]: 04-73: IAudioMeterInformation needs the windows feature Win32_Media_Audio_Endpoints; audio-probe and measure label an Application wallpaper's app with measure::application_pids
- [Phase 4]: 04-74: libVLC volume is the Windows audio session level (measured 0.027 at volume 30), so libVLC stays at 100 and the audio controller carries the volume; mute is the audio track off (D-047)
- [Phase 4]: 04-75: libVLC's set volume and mute are carried by the renderer's audio controller on the audio sessions (with_engine_set), the picture controls and speed are applied by the player; a Use in place keeps the previous theme's values (deferred, same as mpv)
- [Phase 04]: D-048: the built-in video player is Media Foundation's media engine in HWND mode on an MTA worker thread, with a hand-written notification sink (no windows-core direct dependency)
- [Phase 4]: 04-77: Media Foundation loops by the player's own replay on ENDED (its SetLoop ends a video without sound 0.33 s early) and the audio controller carries its volume on the session level; a mute also deselects the audio stream (D-048 amended)
- [Phase 4]: 04-78: argument_tail follows the legacy Processor.Parse quoting; choose takes the process tree and ignores foreign windows; pause and volume of an Application answer Unsupported until 04-80
- [Phase 4]: D-049: Application wallpapers run in their renderer's job and embed the app's own main window; corrections capped at 20 in 10 s, failures after the start reach the renderer through Engine::runtime_failure
- [Phase 4]: 04-80: an Application wallpaper's pause never touches its process: Light silences it (level 0 on its sessions), Heavy also hides its window behind the held picture; sound is a level on the process tree's sessions, never a mute (D-049 amended, maintainer confirmation pending)
- [Phase 4]: 04-81: Round E requirements marked cell by cell: ENG-04, ENG-05, DESK-02, PLAY-03, PROP-05, WAPI-07 Complete; TYPE-06, DESK-05, PLAY-01, PLAY-02, PLAY-04, PLAY-05, PERF-03 stay open with the failed or unchecked step named; PERF-02 completes through an addendum after the offline S7/S8 run Addendum (2026-12-01): after the F1-F7 fixes and re-checks TYPE-06, PLAY-01, PLAY-02, PLAY-04, PLAY-05 and PERF-03 are Complete (rule case 1); DESK-05 stays open for the 04-82 frame-server plan (Fill) and PERF-02 for the offline S7/S8 run; addendum (2026-12-01, offline S7/S8 run): S7 sleep and S8 user switch passed the runbook's checks and both of the maintainer's notes, so PERF-02 is Complete (rule case 1). The earlier text of the bullet and the 04-71 bullet on line 466 stay as history.
- [Phase 04]: 04-82: the built-in player draws its own frames in Media Foundation's frame-server mode (D3D11 device and DXGI device manager, DISCARD swap chain read by PrintWindow, Direct2D with sucrose_engine::fit); D-048 amended
- [Phase 04]: 04-82: Events::presented is guarded by a media generation, so a frame taken before a new source was loaded is not the new media's first frame
- [Phase 04]: 04-83: DESK-05 Complete by the rule (case 1): U4, K1, K2 and L1..L4 passed; the frame-server mode stays, its cost (one run each) is recorded against HWND mode and not tuned
- [Phase 04]: Gap closure (2026-12-01): CR-02 keeps the legacy interaction model (InputType, InputDesktop) and its defaults, recorded as accepted for legacy parity; FLAG-04-51 moves the WebView2 theme-page level into a page script (D-045 amendment); the gap 2 route extends LoadSource (PROTOCOL_VERSION 17) instead of restarting the renderer
- [Phase 04]: 04-84: libmpv removed options (listed but rejected as unknown) are counted, not failed, in the deny-list sweep; every other unreadable option fails it
- [Phase 04]: 04-85: LoadSource (protocol 17) carries the new theme's working copy and folder; a Use in place replaces the running mpv property set and puts back what the previous set wrote
- [Phase 04]: D-050: a Use in place carries the new theme's property set; libVLC returns the adjust options to neutral and the speed to 1.0 and the audio controller takes the new volume and mute (04-86)
- [Phase 04]: 04-87: PortalRequest::kind (exhaustive, no wildcard) is the only request text a Portal log line prints; CR-02 kept for legacy parity with tests and docs only
- [Phase 04]: 04-88: D-048 amended: the built-in player's wait for a vertical blank is bounded at 100 ms by a helper thread (vblank::BoundedWait); pacing falls back to the 4 ms sleep after a timeout
- [Phase 04]: D-045 amended (04-89, FLAG-04-51): a WebView2 theme page takes the 0..100 level from Sucrose's page script and keeps its msedgewebview2.exe sessions at full level; CEF and the generated pages are unchanged; no session is ever muted
- [Phase 04]: 04-90: the theme title became its folder name and the engine, loop and city values were removed from committed docs; git history keeps the earlier text (T-04-152)
- [Phase 04]: 04-91: PROP-02, PROP-05, PLAY-02, ENG-05, DESK-05 and TYPE-06 are Complete by the rule (case 1); the libVLC black stretch on a Use in place (F-91-1) is an open finding, not a seamless switch
- [Phase 04]: Phase closed 2026-12-02: the re-verification passed 7/7 after the fixes of D13 (f32f21d6), D15 (9635f8ac), D14 (ad6d2a68, ec5e4a56) and the first editor window placement (59ee006b); UAT 6/6; accepted F-91-1, the black first CEF start while the antivirus scans the CEF files, and CR-02 for legacy parity (AR-04-21)
- [Phase 05]: Planned in six rounds (05-CONTEXT D-01, maintainer decision 2026-12-03). Round A planned (2026-12-03): 05-01..05-20 (waves 1..20, one plan per wave, parallelization off), threat IDs T-05-01..T-05-40. Research answers (D-06 asset names under .NET_Framework_4.8, D-14 SignPath Foundation, D-16 spike S0 on the PC and S1 in a VM first, D-18 Sync with Desktop on Apply, D-19 license, D-32 fixed placeholder instead of empty fields, D-40 TLS scope, D-41 Simplified Chinese) and the planner's Round A confirmations (Priority proven on the real machine with consent, TRAY-04 marked without a sign-in test, new startup entry written before the old one is removed, DESK-09 W1/W2 desktop steps, pseudo-locale build feature, planned DECISIONS D-053/D-054, protocol 14) are recorded in 05-CONTEXT. Plan check: a frontmatter pass (0 issues, the haiku checker read no task in full), then a content pass by seven parallel checkers by plan group at the maintainer's request: 4 blockers and 18 warnings, then 14 warnings, then 15 warnings at the 3-iteration cap; the maintainer chose one guided extra round, and a narrow fix verification passed all groups with 0 blockers and 0 warnings.
- [Phase 05]: Round A coverage gate override (approved deferral, 05-CONTEXT D-01): the 22 requirements of Rounds B–E (STOR-01..05, THEM-01..05, LIB-05, LIB-07, SVC-01..08, FMT-04, FMT-05) and their 18 CONTEXT decisions (D-04, D-06, D-07, D-09, D-11, D-12, D-14, D-21, D-25, D-27..D-32, D-34, D-38, D-39) are deferred to their round, not dropped; every Round A requirement (UI-06, SEC-01, TRAY-04, DESK-08, DESK-09, DESK-11; UI-04 and TRAY-02 partial until Round E; DESK-10 spike only until Round F) and decision is covered.
- [Phase 05]: 05-01: apply_language takes (language, source, cx) so the language applied log line carries its source
- [Phase 05]: 05-01: a review-list entry whose text differs from its hash is reported as reviewed and does not fail --check; only a stale key fails
- [Phase 05]: 05-01: synth-library --set refuses a value the settings model does not keep as written (Settings::from_slice reads invalid values as the default)
- [Phase 05]: 05-02: the service stores General.Culture as the uppercase Language code and refuses a code outside the 25 languages
- [Phase 05]: 05-02: the General select shows the applied language; a language the Portal has no texts for leaves the previous one and shows the save-failed toast
- [Phase 05]: 05-02: test builds keep the rust-i18n locale per thread (i18n::test_log) so a language-switch test cannot turn parallel tests German
- [Phase 05]: 05-03: the dialog footer keeps the primary action at the right edge in both directions (UI-SPEC: the start edge in RTL); the direction is read from the applied locale at call time, and the scan test is hand-written, no regex crate
- [Phase 05]: 05-04: the background picture's own placement is the only physical line left in the converted Portal files (a photo never mirrors, marked // rtl: physical)
- [Phase 05]: 05-04: the pseudo-locale cargo feature pads English texts by 40% for clipping captures only; off by default, never in CI or a release
- [Phase 05]: 05-05: redirects are followed by sucrose-http itself so every hop meets the https policy; rustls handshake errors (wrapped in io errors) are mapped to ErrorKind::Tls by message to avoid a direct rustls dependency
- [Phase 05]: 05-06: a tray Close goes through the Remove Wallpaper path and the service remembers the closed theme so Open Wallpaper is offered after a Span or Duplicate Close
- [Phase 05]: 05-06: Tray::apply relabels items in place when the item sequence is unchanged and builds a new menu with a new id wiring otherwise; Platform::open_url takes https addresses only
- [Phase 05]: 05-07: Customize in the tray is a direct item for one distinct theme and a monitor submenu for several; the submenu number is the number the monitor shows (display_number)
- [Phase 05]: 05-08: a startup change writes the chosen mode's entry first, reads it back, removes the other modes' entries, then saves RunStartup; the C# task name is refused inside the platform
- [Phase 05]: 05-08: StartupInfo.refusal and StartupRefusal appended under PORTAL_PROTOCOL_VERSION 14
- [Phase 05]: D-053: startup modes - the Scheduler task name and Priority through Winlogon Userinit via a typed elevated verb with backup, read-back and exact removal; a closing service waits at most 20 s for a startup request
- [Phase 05]: The Priority note is the Info alert in the row footer; startup_note returns no sentence for a present Priority
- [Phase 05]: The Startup select rests for every mode while its request is open and recovers on disconnect
- [Phase 05]: The service pid for the foreground grant comes from the pipe (Connection::peer_pid), no protocol change
- [Phase 05]: 05-11: Stay Awake uses only the unelevated per-thread execution state; the legacy elevated powercfg /requestsoverride is not carried over unless a measurement shows that the Rust CEF or WebView2 engines keep the display on while Stay Awake is off (05-RESEARCH A10), which no Round A plan schedules (05-18 K1 is DESK-11's proof on libmpv); 05-18 measured it as the informational step A10 added at the gate: both web engines keep the display on while a web video plays with Stay Awake off, so the carry-over is now a pending maintainer decision (Pending Todos)
- [Phase 05]: 05-11: the Hide desktop icons checkbox is drawn only from the state the service read and is disabled while that state is unknown; the Portal never flips it on click
- [Phase 05]: Slideshow detection reads the BackgroundType registry value first and IDesktopWallpaper GetStatus second, as the legacy GetModeRegistry does (05-12). Superseded (2026-12-05, debug desk-09-slideshow-not-disabled, cdd456cb): the shell's state decides; BackgroundType only rules a slideshow out (see the bullet below).
- [Phase 05]: Every OS picture and slideshow write goes through the OsWallpaperOps trait with a recording fake; no test or scratch run writes the real desktop picture (05-12)
- [Phase 05]: A failed Background Image apply turns the setting off and puts the saved picture back where a Sucrose picture is still on show; while the setting is on, a wallpaper that stops (tray Close, a rule that closes every wallpaper, the exit) puts the saved picture back, as the legacy Kill.Stop does (05-12)
- [Phase 05]: 05-13: SETTING_ROWS keys are the legacy localization keys of a row's own text; the table and each page's KEYS are cfg(test); the Internet Agent row shows the User-Agent of Sucrose's own HTTP requests (stored value if it matches the server pattern, else the legacy default; web wallpapers get the stored value as it is), cut to 100 characters for display
- [Phase 05]: 05-14: machine translations for AR, HE, CS, DA, DE, EL use the legacy glossary; names and words that stay English are listed under same-as-english in the review lists
- [Phase 05]: 05-14: a locale file that is added or edited rebuilds the Portal and the service (both build.rs print `cargo::rerun-if-changed=locales`, 05-14 review RP-1); no touch of main.rs is needed
- [Phase 05]: 05-15: machine translations for ES, FR, HI, ID, IT, JA use the legacy glossary; a monitor is named with each language's legacy word for screen or display, and Japanese quotes legacy option labels in corner brackets
- [Phase 05]: 05-15: two tray condition names differ from a wrong legacy Performance title (FR Full Screen accent typo, JA Graphic Italian text) and are named exceptions in the xtask test
- [Phase 05]: Machine translations of the Rust-only strings into KO, MS, NB, NL, PL and PT: every key marked for review; Service.Condition names, the Wallpaper group heading and the Appearance and Library headings come from the legacy file of the language; the Portal type-name test names exceptions for MS Url and NL Application (the PT Video exception was removed by the 05-16 review: the texts match)
- [Phase 05]: Startup and Use labels are quoted exactly as the legacy file of each language draws them (KO in curly quotes); Malay Use is "Guna"
- [Phase 05]: Polish names the bin as "folderu Kosz" and counts with "liczba: N" so neither the bin name nor the numeral needs declining
- [Phase 05]: 05-17: sentences naming a Startup option or the Use button quote the legacy label inside quotation marks in RO, RU, SV, TR, UK and ZH; the Portal type-name test got a COMPOUNDS list for row titles that write the type inside a longer word (SV, ZH)
- [Phase 05]: 05-18: requirements marked cell by cell by the Complete rule: SEC-01, TRAY-04, DESK-08 and DESK-11 Complete; DESK-09 stays open (W2: the Windows slideshow is not turned off), UI-06 stays open (R1 waits for the RTL glyph-order limit 1). Addendum (2026-12-05): DESK-09 Complete (rule case 1) after the fix cdd456cb, the toggle's human-verify run, the Background Image apply check and the Windows Slideshow live-row check of quick 261205-743, W2 by its corrected check, accepted by the maintainer on 2026-12-05 ("Kabul ediyorum"), G6 by its original line `os slideshow checked active=true changed=true` observed after the fix (05-18 SUMMARY addendum).
- [Phase 05]: 05-19: the Windows.UI.Xaml bindings are generated into the spike (src/xaml.rs, gen-xaml bin) because the windows crate 0.62 has no Xaml namespace; the XAML half of the hook is proven only by 05-20's LogonUI run
- [Phase 05]: D-055: lock screen spike outcome: S0 and SB0 passed, S1 in Windows Sandbox showed live frames (30.1 fps) on build 10.0.26300.9974, unlock not checked; Round F starts with the unlock check, still image is the fallback
- [Phase 05]: debug desk-09-slideshow-not-disabled (cdd456cb, 2026-12-05): a slideshow is decided by the shell (`IDesktopWallpaper::GetStatus` DSS_SLIDESHOW or `GetSlideshow` images); `BackgroundType` only rules a slideshow out (a kind other than 2) and decides alone only where the shell cannot be read, because Windows Settings writes it, not the shell; this supersedes the 05-12 detection order above (BackgroundType first, GetStatus second); Sucrose never writes `BackgroundType`
- [Phase 05]: quick 261205-743 (2026-12-05): the Windows Slideshow row path with a slideshow already active at the job needed a real run, not an accepted reasoning; asked after an independent verification, the maintainer chose "3 dk satır kontrolü" (the 3-minute row check) over accepting the reasoning and over leaving DESK-09 open. It passed (`os slideshow checked active=true changed=true`, one monitor, release build of cdd456cb), so G6 is met by its original line and DESK-09 is Complete by case 1, with W2 counted by its corrected check, which the maintainer accepted on 2026-12-05 (next bullet); G6's `os wallpaper set` and `os wallpaper restored` lines come from 05-18 W1 on 3f71a439, a path `cdd456cb` did not change; the toggle path's other lines (`os slideshow checked active=false changed=false`) stay explained by the 05-18 correction note
- [Phase 05]: quick 261205-743 (2026-12-05), maintainer decision on W2's corrected check: the planned W2 read-only check (BackgroundType no longer 2 after the Use) never passed after the fix, because only the Windows Settings app writes that value (it reads 2 with Settings closed even after the slideshow ended); the replacement check is that the shell says the slideshow ended (GetStatus/GetSlideshow), no picture change in 70 s, and Settings shows Picture when opened (it did in all three runs). After a second independent verification the maintainer was asked whether he accepts it or leaves it to verify-work (DESK-09 reopened) and answered "Kabul ediyorum" (= I accept). DESK-09 stays Complete; W2 counts by the corrected check, G6 by its original line (05-18 SUMMARY addendum, "Maintainer decision on W2's corrected check"); the U4 read-only probe ran only before the fix (disclosed)
- [Phase 05]: D-056: Rust 1.100.1 and gpui-kit =0.13.0 with gpui-pre =0.3.16 in lockstep (gpui-kit 0.12 skipped; Zed #67281 and #67847 are in the published gpui-pre-windows 0.3.16); no fork or patch
- [Phase 05]: 05-24: a store search result is a list of owned key pairs computed on the background executor with a generation number; a preview request is served before queued cards
- [Phase 05]: 05-25: a store install runs on its own thread (one at a time) so the page's cards and previews go on; the worker stays alive while it runs
- [Phase 05]: 05-26: Auto Start runs handle_use on the service loop (store_auto_start); a refused Use leaves the install as Done and logs store auto start skipped
- [Phase 05]: 05-26: the leftover cleanup runs on the store worker thread only when no other install runs; installs are limited to 3 running and 100 waiting
- [Phase 05]: The Download post is sent in install_theme after the local setup and before the first listing request, only when General.TelemetryData was on when the click was accepted (carried in StoreParams.telemetry into the InstallRequest)
- [Phase 05]: The identity GUID is cached once per process in a static OnceLock (not on the worker); only the GUID is kept and it is never logged; the identity has no SHA-256 fallback (pure Rust md-5)
- [Phase 05]: 05-28: the Search post is gated in StoreWorker::search by General.TelemetryData read when Searched arrives; the worker is not started with it off
- [Phase 05]: 05-29: Report Theme uses the new key Portal.StorePage.MenuReport; a report the server would refuse ends Failed without the check
- [Phase 05]: 05-30: the Store group of the Personal page reuses the legacy key Portal.Area.Store, so no new locale key was added
- [Phase 05]: 05-31: Hebrew store and install terms follow the legacy store tip (חנות) and the verb התקן, not the legacy Area.Store and MenuInstall strings (shopping center, upload); German uses Themenladen
- [Phase 05]: 05-33: STOR-04, STOR-05 and FMT-05 are Complete by the Complete rule; STOR-01, STOR-02, STOR-03 and UI-06 are left to /gsd-verify-work (B1 defects, M1 one round, M4 +10.8 MB, A2 isolate capture failed). Addendum (2026-12-08): the Round B UAT re-ran B1, M1 and M4 (05-UAT.md tests 1-2) and all passed, so STOR-01, STOR-02 and STOR-03 are Complete (rule case 1, quick 261208-prc); UI-06 waits for 05-37
- [Phase 05]: 05-33: G4 read through theme used and the maintainer's confirmation, because the Per display Use path does not log wallpaper placed
- [Phase 05]: D-060: every text tooltip wraps at 260 px and shows the drawn text; a theme text's tooltip follows its own direction; overlong words are broken; the editor draws a theme's labels in their own direction
- [Phase 05]: 05-35: Library and Store tab tooltips go through text_tooltip; paths, argument values and the user agent through own_direction_tooltip
- [Phase 05]: 05-36: Restore Default button on a text_tooltip wrapper (uk label 263 px as a component tooltip); the other 13 component tooltips keep their own tooltip behind a // tooltip: <key> marker, measured in 25 languages
- [Phase 05]: 05-37: UI-06 Complete by case 1; tooltip check T1, T2, T3 passed on a release build (G-05-3a, G-05-3b seen closed)
- [Phase 05]: Round C planned (2026-12-08): 05-38..05-54 (waves 38..54) for themes (THEM-01..05, FMT-04, LIB-07; LIB-05 partial until Round D, UI-04 partial), threat IDs T-05-80..T-05-113; maintainer decisions recorded in 05-CONTEXT D-01 "Round C scope" and its "Planner confirmations (2026-12-08)"
- [Phase 05]: Round C coverage gate override (approved deferral, 05-CONTEXT D-01): the requirements of Rounds D–E (SVC-01..05, SVC-07, SVC-08; SVC-06, UI-04 and TRAY-02 partial) and their 12 CONTEXT decisions (D-04, D-06, D-07, D-11, D-12, D-14, D-21, D-28..D-31, D-34) are deferred to their round, not dropped; every Round C requirement and decision (D-25, D-26, D-27, the D-01 Round C bullets) is covered
- [Phase 05]: The two dates of the Theme Review dialog come from sucrose_platform::local_date_time (Windows time zone and locale pattern; UTC marked UTC elsewhere): the workspace has no date crate and none may be added
- [Phase 05]: 05-39: the Delete Theme icon is Trash (the gpui-kit icon set has no Trash2) and the bin names reuse library::bin_name; a name that is not one library folder, a staging folder, a link and a vanished folder all answer Missing, only a refused bin is Failed
- [Phase 05]: 05-40: zip 9.9.0 carries deflate-flate2 and deflate-flate2-zlib-rs (flate2 needs a backend when sucrose-core builds alone); Cargo.lock gained zip, constant_time_eq, typed-path and nix (approved, D-01 addendum)
- [Phase 05]: 05-40: the import does not remove old .tmp folders itself (cannot tell a running store install's staging); the store worker's clean_leftovers and the scan's .tmp rule cover a crash
- [Phase 05]: 05-41: Reason Descriptions list the refused codes only, once each; a lost service connection ends the import dialog wait; a pick is split by count and by encoded request size
- [Phase 05]: 05-42: a create reports Done from the theme worker and the service loop upgrades it to Started when Auto Start applies the Use; dead-create staging folders are recognised by an empty .creating marker
- [Phase 05]: 05-43: the YouTube tile shows SquarePlay because the pinned icon set has no Youtube icon; Create Theme sends no Stop Creating (no cancel request in the IPC)
- [Phase 05]: 05-44: gif_preview writes the default preview itself on a non-GIF, damaged, too large or slow source, so a create never fails for its preview
- [Phase 05]: 05-44: Stop Creating is a per-create cancel flag in the theme worker; a cancel for a finished create does nothing
- [Phase 05]: 05-45: a Video theme preview is a looping 320 px GIF grabbed by a Media Foundation source reader (RGB32 scaled by the advanced video processor), default preview on any failure; the frame delay keeps a slow video's own spacing
- [Phase 05]: 05-46: the folder guard checks the name of the picked file's folder twice (as given, then resolved) before any listing, and copy_tree_cancellable skips every folder that holds the destination
- [Phase 05]: 05-47: SaveOutcome::Saved carries the version as text (LegacyVersion cannot be read by postcard); the Edit Theme dialog is dialogs/edit.rs with open_edit beside open_create
- [Phase 05]: 05-48: the export runs on the service's theme worker and writes only through <destination>.part and a rename; a premium theme is refused by the Portal and again by the service
- [Phase 05]: 05-49: the Share dialog's StoreRefresh answer goes to the dialog first and to the store page only when it is on screen
- [Phase 05]: 05-50: the library page takes no file drop while a dialog is open (modal); the Theme Import dialog takes drops on its own box while it runs
- [Phase 05]: 05-50: only an http or https address (legacy IsUrl) is taken from a dropped .url file; the first URL= line decides
- [Phase 05]: D-061: gpui-pre-windows 0.3.16 as a second crate in the Taiizor/gpui-pre repository at one rev with gpui-pre (6043e558), so a link dragged from a browser reaches Create Theme
- [Phase 05]: 05-53: Round C Portal strings machine translated into KO, MS, NB, NL, PL, PT, RO, RU, SV, TR, UK and ZH; awaited-translation filter removed from the locale test
- [Phase 05]: 05-54: THEM-01, THEM-02, THEM-03, THEM-04, FMT-04 and LIB-07 are Complete; THEM-05 is left out (case 2): proof G7 failed because the maintainer's own click made a first real upload besides the approved one (two HTTP 200, no 422), flagged for /gsd-verify-work. Addendum (2026-12-09): the maintainer accepted the two HTTP 200 publishes at /gsd-verify-work (05-UAT.md test 5), so THEM-05 is Complete (05-54 addendum, quick 261209-n5s); G7 stays a measured FAIL
- [Phase 05]: 05-54: the measurement drivers rest 10 s before and 40 s after the theme worker stopped (commit 1a8173d4) so a measurement beside them can read the level after the worker; M1 passed by 0.11 MB (+9.89 MB against 10 MB)
- [Phase 05]: 05-54: Windows CI is red on themes_create_a_video_theme_through_the_service (the tone fixture is not generated in CI); the orchestrator fixes it after the SUMMARY
- [Phase 05]: 05-55: the installation ID is made in load_settings before any worker starts and travels inside each request; a fresh file has both data switches off and no answer, a migrated C# file with both off counts as answered (D-42, D-43)
- [Phase 05]: 05-55: PortalEvent::Settings(PortalSettings) is appended so the Portal learns a new installation ID; 05-67 reuses it
- [Phase 05]: D-062 recorded: consent before any post, random installation ID, store search only (supersedes parts of D-018 and D-024)
- [Phase 05]: 05-57: the telemetry host acts only on a change of the wanted answer, and a new installation ID reaches the running module through a shared slot
- [Phase 05]: 05-58: the telemetry module thread waits for the smaller of the Online and the Analytic due time, so one thread serves both schedules; a 4xx counts as a rejection and the third stops the Analytic post for the run, network errors, 5xx and a payload the server would refuse keep the 10-minute cadence
- [Phase 05]: 05-59: crash report JSON order follows the C# ThrowExceptionData class; a renderer re-reads the settings file at the panic; the profile folder is scrubbed to ~ in report texts
- [Phase 05]: 05-60: Clear Logs dates today in UTC (the sucrose-log daily appender names files in UTC) and keeps the files of the running processes; the bundle name uses local time
- [Phase 05]: 05-61: the crash dialog reporting line follows what the crash process saved, not what was allowed; the Portal panic hook is installed by main(), never by PortalApp::new (tests)
- [Phase 05]: 05-62: the service start marker is written only after the endpoint was bound and removed by Drop, at a clean exit and at WM_ENDSESSION; a panic keeps it
- [Phase 05]: 05-62: a renderer notice is dropped once its slot is no longer in fleet.stopped; the tray notice line is a thread-local read by tray_tooltip
- [Phase 05]: 05-63: cycling Same follows the target monitor's theme, Target with a target that plays nothing changes nothing, the target monitor is applied last so Library.Selected ends as its theme; candidates are the compatible playable themes in the Portal's sort order
- [Phase 05]: 05-64: the cycling clock is held while Fleet::rule_state is Paused or Closed and continues with the time left; a step that meets a fresh interval (under 1 s old) does nothing, so a tray Change Wallpaper and the timer change once
- [Phase 05]: 05-64: CyclingView lives in sucrose-ipc; the Welcome's exclusion list is bounded (200 names of at most 100 bytes), the file keeps all names
- [Phase 05]: 05-65: the Header owns the CyclingDialog and the app feeds it through Header::cycling(); the screens row follows the broadcast placement mode; the status line puts a held clock before too few themes before the countdown
- [Phase 05]: 05-66: each Discord pipe is owned by a helper thread (one request, one reply, bounded wait); a Windows synchronous pipe handle cannot read and write at once
- [Phase 05]: 05-66: with Connection Refresh off the Discord module asks PING every 30 s so a closed Discord is noticed; no loop timer (the thread keeps its own clock)
- [Phase 05]: 05-67: restore and reset are applied on the service main loop; the system worker only reads and checks the backup (SystemReport), a restore keeps the installation ID and takes the backup's consent answer
- [Phase 05]: 05-68: Clear Library removes the DisplayAssignments entries instead of emptying each Theme, so no monitor names a theme that is not there
- [Phase 05]: 05-68: the clears share Fleet::library_move with the library move (ClearFlow, MoveStage::Clearing), so every Busy and exit rule of a move applies to them
- [Phase 5]: 05-69: every clear on the System page is off until the first size measurement; Clear Library counts themes, not bytes
- [Phase 05]: 05-70: the reason of an unusable backup is localized by mapping the six fixed service sentences to Portal.SystemSettingPage.Unusable.* keys, guarded by a source-scan test; a Settings event reloads the library with update_settings, not load
- [Phase 05]: 05-72: ES, FR, IT keep the SI time units h, min, s (same-as-english); HI, ID, JA use their own short units
- [Phase 5]: 05-73: KO, MS, NB, NL, PL, PT reuse each language's own Rust-only and legacy terms (PL motyw, PT o Sucrose, NL herstellen vs opnieuw instellen); units equal to English are same-as-english
- [Phase 05]: 05-74: Swedish tells Restore (Återställ inställningar) from Reset (Nollställ inställningar) because the legacy reset row already uses Återställ
- [Phase 05]: 05-75: SVC-01, SVC-02, SVC-07 and LIB-05 are Complete; SVC-08 is case 2 (R7: empty Library.Location after the classic restore); SVC-05 and SVC-06 are case 2 (real-server acceptance not checked); TRAY-02 and UI-04 stay partial
- [Phase 05]: D-054 Accepted with option (a): elevated verbs run in sucrose-elevate.exe (static VC++ runtime, imports checked by cargo xtask check-imports in ci and CI)
- [Phase 05]: D-063: update packages carry an Ed25519 signature file (.sig per architecture and release, canonical signed text, two embedded keys, SUCROSE_UPDATE_KEY)
- [Phase 05]: 05-81: the compact Update window takes only running states until it has asked for its check; Stop Download only sends StopUpdate and the window shows Stopped
- [Phase 05]: 05-83: UpdateLimit accepts Kilobyte, Megabyte, Gigabyte or the stored unit, so a migrated Terabyte keeps its value editable
- [Phase 05]: D-065: the Stay Awake override is carried over (sucrose.exe and msedgewebview2.exe, recorded under HKLM Software Sucrose PowerOverride, exact removal)
- [Phase 05]: D-066: per-user install in LocalAppData\Sucrose\App with stage, verify and swap; package = setup stub + zip payload + files.json + trailer found before the Authenticode certificate table (05-86)
- [Phase 05]: 05-87: shortcut and Uninstall-entry failures after the startup entry moved are warnings in InstallReport.warnings, not a rollback; the C# entries cannot be restored
- [Phase 05]: 05-87: the one UAC prompt (userinit-replace-legacy) runs first in the startup conversion, so a refused prompt changes nothing and the whole install rolls back
- [Phase 05]: 05-88: the setup window holds its language itself (Texts) and stores the consent answer when the install enters its first swap stage, through the Stop gate
- [Phase 05]: 05-89: D-028 amended in place: the setup installs the VC++ Redistributable when missing or older than VC_REDIST_MIN (Microsoft signature check, the OS's own prompt); WebView2 stays user-side
- [Phase 05]: 05-90: the uninstaller acts only on a Rust install (App\files.json) and keeps the install folder when a step fails, so Try Again finishes; a refused machine-wide prompt never stops the rest and ends on the one-entry-left page
- [Phase 05]: 05-91: the version resource is compiled per binary with embed-resource compile_for and manifest_required; SUCROSE_BUILD_VERSION accepts exactly four plain numbers of at most 65535 (build scripts and sucrose-core)
- [Phase 05]: 05-92: D-064 release signing through SignPath Foundation; one SignPath request per stage covers all three architectures (two approvals per release); the installer stage cuts the signature off the signed setup to get the unsigned stub
- [Phase 05]: 05-93: Sandbox trial packages are cached in target/sandbox/trial-build and package --trial-update writes to target/package-trial, so a trial package never lands next to the real 26.11.22.1 package
- [Phase 05]: 05-93: the C# trial package size is read from the live release list for the .exe asset (357,392,312 bytes); the 342,270,463 of the plan text is the .7z
- [Phase 05]: 05-94: Portal.OtherAbout.CheckForUpdates reuses each language's legacy MenuUpdate text; .7z/.exe and four DA/DE setup texts listed under same-as-english
- [Phase 05]: 05-98: SVC-06 and UI-04 Complete; SVC-03, SVC-04, TRAY-02 left to 05-99; PP deferred (sonra), the 05-98 packages were built before the K1 release keys
- [Phase 05]: 05-99: SVC-03, SVC-04 and TRAY-02 are Complete (case 1); the conditional C7 update-window cell is judged not applicable because a Portal window was open at the check
- [Phase 05]: 05-99: REQUIREMENTS.md SVC-04 reworded to the SignPath wording the maintainer confirmed on 2026-12-15 (05-CONTEXT D-01 item 3)
- [Phase 05]: 05-99: the Sandbox generator takes the signed release installers and pins the classic keys below Properties (four generator defects fixed before the run)
- [Phase 05]: 05-100: percent-only tray relabels log at DEBUG via tray_menu::progress_only; no percent filter in update.rs
- [Phase 05]: 05-102: an --update run of the setup starts the intact Sucrose again on every end before the swap when no process runs from App; exit code 1 when nothing was installed, 0 when installed (D-066 amended)
- [Phase 05]: 05-104: the setup's close request answer decides nothing; a failed, refused or unanswered request is logged and the stop of the pids found before it goes on
- [Phase 05]: D-067: gpui-pre-d3d11 as a third crate of the Taiizor/gpui-pre fork at rev 72cf839c; the three [patch.crates-io] lines move together, the new unsafe lives in the fork crate
- [Phase 05]: Round F planned (2026-12-16): 05-109..05-122 (waves 109..122, one plan per wave) for DESK-10, threat IDs T-05-300..T-05-339; the S1 run before the planner selected live playback (05-ROUND-F-S1-RECORD.md); maintainer decisions recorded in 05-CONTEXT D-01 "Round F scope" and its "Planner confirmations" (items 1-12); requirement and decision coverage gates passed (DESK-10, 45/45 decisions), nothing deferred
- [Phase 05]: D-068: lock screen S1 outcome recorded; live playback through the DLL with the still image as the fallback; 26100 is the first verified build; gone-class HRESULTs at the unlock end the session quietly (no restore on gone elements); crash guard resets only on 1 s of the password screen, the images going away after a first frame, or a quiet end
- [Phase 05]: 05-110: a Video medium starts the lock screen worker and ends in the decoder fail-safe until 05-111; GifSource::next_frame returns a Result; a not_found status is also written when no LogonUI window is found within 30 s
- [Phase 05]: 05-111: DecoderKind is hardware, software or gif (was media_foundation or gif); the status follows the decoder the frame thread actually opened
- [Phase 05]: D-069: lock screen production design (one folder under Program Files, signature parity, the medium over an identification-only pipe)
- [Phase 05]: 05-113: the uninstaller names the lock screen's provider key and install folder as two entries left; sucrose_lockscreen.dll is one of Sucrose's own files in every package
- [Phase 05]: 05-114: the maintainer chose Düzelt after the early Sandbox run: Round F stops for a /gsd-debug session on the missing end line of two live locks (GIF and video with sound) and the null Status.json end before 05-115
- [Phase 05]: 05-114: xtask links the static VC++ runtime on every windows-msvc build (xtask/build.rs) and the round-f-early generator refuses a program that imports the VC++ runtime; step files compare exit codes as text
- [Phase 05]: 05-115: Enable off is keyed on the theme after the Sync rule; an unusable Library.Selected is passed over for the dialog's theme; an unplayable extension is Failed, an empty or missing medium is MediumMissing
- [Phase 05]: 05-116: lock screen support is StillImageOnly where live cannot run and lock_screen_picture is true; Unsupported only when both capabilities are false
- [Phase 05]: 05-116: the person's own lock screen picture is saved once (original file, else picture stream) and set back on Off; unknown previous leaves the theme's picture and the view says so
- [Phase 05]: 05-117: the Lock Screen menu item is offered by the platform's own capabilities until the service answers, then by its live support view; the Portal reads GetLockScreen after every first Welcome
- [Phase 05]: 05-118: a refused or failed setup lock-refresh is logged and never undoes the update; the old DLL keeps working until the next Apply
- [Phase 05]: 05-119: Round F lock screen texts in 12 languages use Windows' own screen names; the Japanese wording test lets ロック画面 and サインイン画面 stand
- [Phase 05]: 05-121: the round-f Sandbox trial has networking on because the setup downloads the VC++ runtime the Sandbox lacks
- [Phase 05]: 05-122: DESK-10 closed under Complete-rule case 1 (Sandbox F1..F8 on 26100.9974 and the maintainer's PC on 26300.9974); K5 and K6 rest on the orchestrator's adjudication, one PC LogonUI process has no DLL session in the copied log (for /gsd-verify-work)
- [Phase 05]: /gsd-verify-work 5 (2026-12-17): test 18 re-recorded as pass on the maintainer's 261216-moq re-check (the gap tool counts only phase plans as resolutions); tests 22 and 23 deferred to ROADMAP backlog 999.1 and 999.2 (before the first signed release); 05-VERIFICATION passed, Phase 5 complete
- [Phase 06]: 06-01: 06-PROBE.md sets the macOS surface level to the desktop window level (run 51064149715), not icon level minus one; 14.x and a desktop with a picture wallpaper or icons are unobserved, so the real-Mac session checks it
- [Phase 06]: 06-01: hosted macOS runners offer only the Apple software OpenGL renderer and backing scale 1; the accelerated path and Retina scaling are not provable in CI
- [Phase 06]: 06-01: D-070, minimum macOS 14.2; CI checks minos on the binary of the workspace test build
- [Phase 06]: 06-02: macOS libmpv is IINA's dylib set of 2026-11-13, mirrored as the release engines-libmpv-macos-20261113 (prerelease, latest off, the maintainer approved) and pinned per flavor; D-071
- [Phase 06]: 06-02: the macOS libmpv set ships under GPL-3.0-or-later (IINA builds FFmpeg with --enable-version3); the source offer cites iina/deps-buildscripts at f158f0b4
- [Phase 06]: 06-02: a universal dylib set is placed in target/debug/mpv (and release), not in the apple triple folders; fetch-engines places only rows of the host OS
- [Phase 06]: 06-03: the macOS loop is NSApplication on the main thread; wake and quit use the main dispatch queue, which is not drained again inside one of its own blocks, so a later engine that spins a nested run loop inside the handler must not wait there for main-queue work
- [Phase 06]: 06-03: LoopTimers set and kill act at once on the main thread; block2 is not declared until a plan calls it (Cargo warns for an unused dependency)
- [Phase 06]: 06-04: the Unix socket mode 0600 is set with chmod after the bind; interprocess 2.4.9 refuses ListenerOptionsExt::mode on macOS, only Linux also passes it
- [Phase 06]: 06-04: D-072 records the Unix endpoint (private per-user folder, lock file, peer uid check)
- [Phase 06]: macOS monitor identity is the display UUID; RectPx is CoreGraphics points times the largest backing scale (D-073)
- [Phase 06]: The macOS surface level is the desktop window level (probe run 51064149715), one constant in os_macos/surface.rs; the real-Mac session still checks it
- [Phase 06]: The frame_points of the macOS attach log is the window frame read back, in CoreGraphics points (the space of the window server bounds)
- [Phase 06]: 06-06: macOS searches libmpv only in <exe>/mpv and <exe>/../Frameworks/mpv; sucrose carries both run paths, the engine crate's integration tests reach <profile>/mpv from Cargo 1.100's build/<pkg>/<hash>/out layout
- [Phase 06]: 06-06: sys.rs (with the render API) is regenerated in the rust container, as in 02-01, because libclang is not installed on the maintainer's machine
- [Phase 06]: 06-07: macOS mpv draws through the render API on a render thread; BLOCK_FOR_TARGET_TIME off and video-timing-offset=0, so the draw lock never spans mpv's wait (D-074)
- [Phase 06]: 06-07: hosted macOS runners run only the Apple software renderer; the accelerated OpenGL path is proven by nobody before the real-Mac session
- [Phase 06]: The macOS tracer proves playback by the service and renderer logs, the window server list, a restart after a kill and two screenshots half a loop of the video apart
- [Phase 06]: A dropped macOS surface releases its window and view inside the drop autorelease pool; released outside it, the window server kept listing the window
- [Phase 06]: rust.yml runs the macOS engine test and tracer with --workspace --test (no rebuild), and a failed libmpv fetch does not skip the rest of the leg
- [Phase 06]: 06-09: one window cannot span two displays with separate Spaces on; two clipped windows show their own parts for a layer and for OpenGL (06-14 builds one renderer per monitor)
- [Phase 06]: 06-09: the screen saver posts didstart and screenIsLocked but no didstop on any hosted image; 06-10 must not rely on didstop, and a runner test that starts the screen saver goes last in its job
- [Phase 06]: 06-09: SMAppService registers the bundled agent signed ad hoc and self-signed on the hosted images; --login arrives and a child in its own session survives unregister
- [Phase 06]: 06-09: adding a virtual display changes the arm64 runner's main display size; runner tests read the display rectangles again after adding one
- [Phase 06]: 06-10: the screen saver state also ends at screenIsUnlocked and when its seen process is gone, because didstop did not arrive in the probe
- [Phase 06]: 06-10: SIGTERM is caught and read by a dispatch source; a quit request without a power-off notice is refused and becomes Quit
- [Phase 06]: 06-10: performance_signals is true on macOS, so the default rules close the wallpaper on lock, sleep and user switch and pause it for the screen saver
- [Phase 06]: 06-11: the macOS desktop surface keeps the CoreGraphics rectangle in points and puts itself back after display and Space changes
- [Phase 06]: 06-11: the macOS held frame refuses a picture that is not 32 bpp with 8 bits per channel (Heavy stays Light); D-044 amended, no new decision number
- [Phase 06]: 06-12: the macOS window in front is one of the frontmost application's own layer-0 windows, a covering one first; a covered display is taken whole, and a window below a notch counts only with no menu bar listed on that display
- [Phase 06]: 06-12: the Focus and desktop-sound rules act on macOS with the D-13 approximation; render.rs DesktopFocus still reads the macOS desktop as not the desktop (deferred to Round D)
- [Phase 06]: 06-13: SIGTERM becomes Quit only for the macOS service; a renderer keeps the default action so the service starts it again
- [Phase 06]: 06-13: on macOS a covering window of the frontmost app counts as fullscreen at level 0 or above (widens the 06-12 rule); fallback and Finder rule stay on level 0
- [Phase 06]: 06-13: the macOS power-off notice is believed for 60 s; a lock is also checked against the session dictionary every 5 s
- [Phase 06]: 06-13: the screen saver test is the last desktop step on the macOS legs (it leaves the session locked); 06-17, 06-25 and 06-26 add theirs before it
- [Phase 06]: 06-14: Span on macOS is one part per monitor while displays have separate Spaces (D-075): Assignment.picture carries the union, PROTOCOL_VERSION 18, the engine view is a subview of the content view
- [Phase 06]: 06-15: the Windows power override of the Stay Awake switch is asked for only where priority_startup is true (the elevated helper exists)
- [Phase 06]: 06-15: on a two-GPU Mac, Default and PowerSaving answer Failed (macOS decides) and HighPerformance answers Unchanged
- [Phase 06]: 06-15: a missing GPU preference is logged at info once per process with Platform::gpu_preference_reason
- [Phase 06]: 06-16: the macOS save panel gets the filter's extensions as allowed file types (deprecated setAllowedFileTypes), so its replace question is about the written name
- [Phase 06]: 06-16: Quick Look is bound through the Objective-C runtime (no new crate); the CGImage becomes pixels inside the completion handler
- [Phase 6]: 06-17: the macOS tray menu stays on the NSStatusItem (tray-icon's click view is taken off), so AppKit opens it for the mouse, the keyboard and VoiceOver
- [Phase 6]: 06-17: macOS closes an open menu when the loop is asked to stop and builds the first tray on the loop's first turn; Windows is unchanged
- [Phase 6]: 06-17: a save panel macOS cannot make gives no file and is logged only, without a second attempt (the call held the main thread for a minute on one hosted image)
- [Phase 6]: 06-17: AppKit factories that can answer nil are asked as Options, because a binding panic inside a callback ends the process
- [Phase 06]: 06-18: a macOS hide records the current value even when a record exists (a record the user overtook would give back the wrong value)
- [Phase 06]: 06-18: a log out during a running desktop icons change writes the value from before and keeps the record for the next start
- [Phase 06]: 06-18: with Finder not running only its preference changes and the Portal gets a failed answer (D-076)
- [Phase 06]: 06-19: on macOS a restore goes by the records of Desktop/State.json, not by Engine.BackgroundImagePath (D-077)
- [Phase 06]: 06-19: a record whose earlier picture is unknown or gone stays with its copy on show and does not by itself keep the Space watch on
- [Phase 06]: 06-20: the service ignores the stored slideshow wishes where os_slideshow is false (macOS); the stored values stay
- [Phase 06]: 06-20: the lost-picture toast is sent once for each time Background Image goes off after it was on, never by a stop or a start
- [Phase 06]: 06-20: a Desktop/State.json that cannot be read is never written over; a change that needs a record is refused (D-076 addendum)
- [Phase 06]: 06-20: a macOS picture record is marked done and kept with its copy until the 32-record limit, because other Spaces can show the same copy (D-077 addendum)
- [Phase 06]: On macOS a turned-off login item is told by the permission note alone; Windows and Linux keep their sentence (06-21)
- [Phase 06]: A permission note rereads its state at window activation only while its page is shown and the note shows (06-21)
- [Phase 06]: 06-22: macOS's reopen event is handled by all three processes of Sucrose.app (D-078): the service as for a second sucrose, a renderer by asking it, the Portal by raising itself; the Portal also activates itself on a Focus on macOS except for the Update window
- [Phase 06]: 06-22: cargo xtask app-bundle builds the development Sucrose.app (ad hoc or SUCROSE_MAC_SIGN_IDENTITY, replaces only a dev.sucrose.Sucrose bundle); its agent names sucrose --login, which is parsed from 06-23 on
- [Phase 06]: [06-23] D-079: on macOS Normal startup registers the login item inside Sucrose.app, else writes a LaunchAgent file, never both; the status after registering decides
- [Phase 06]: [06-23] sucrose --login starts Sucrose in a session of its own only when no service answers; an item waiting for approval is kept on macOS only
- [Phase 06]: [06-24] D-080: a Unix service renews the times of its socket, lock and folder 5 s after the start and hourly and repairs what is gone; a listener removes its socket file only while it is its own
- [Phase 06]: [06-24] Review fixes of the macOS picture path: Spaces stay watched after a finished copy, the earlier picture outlives the 32-record limit, an unrestorable picture is not set, an owed record ends after 30 days (D-077 addendum e to i)
- [Phase 06]: 06-25: a newly registered macOS login item that does not start within 30 s is replaced by the LaunchAgent file (D-079); the file stays since the debug session of 2026-12-24 (labels of their own, D-079), and Startup stays partial on macOS because no real login was tried
- [Phase 06]: 06-25: DESK-09 defect fixed on Windows and macOS (0a96c055: a Use after a start with no theme skipped the OS picture); Windows real-desktop recheck is for /gsd-verify-work
- [Phase 06]: 06-26: service tests run on Windows and macOS; a test that waits for a later round returns through needs(test, Need), and one that needs two rounds names the later
- [Phase 06]: 06-27: texts that name a macOS thing use Apple's name for it (from memory, unchecked on a Mac); Sucrose's own words follow each language file
- [Phase 06]: 06-28: the Turkish review list holds only the 32 new keys of Round B; the awaited-translation filter of 06-20 is gone, so a new English key needs its translations before the locale test passes
- [Phase 06]: 06-29: MAC-01 and MAC-04 stay Pending after Round B; every MAC-01 part and 3 of 4 MAC-04 parts have a real-Mac row (06-CONTEXT D-01, D-38)
- [Phase 06]: 06-29: Round B closes on CI run 51606664000 (b003b900, all ten jobs green); push 5 needed no repeat
- [Phase 06]: Round C planned (2026-12-24): 06-30..06-51 (waves 27..48), threat IDs T-06-63..T-06-104, six pushes; maintainer decisions D-53..D-57. Plan check: a structural pass (0 blockers), a content pass by eleven checkers and a cross-plan reader (blockers and about 40 warnings), a revision by eight parallel revisers, then a narrow fix check of every plan: all resolved, one word fixed by hand. The first planner ran out of context after 06-44; a second one wrote 06-45..06-51
- [Phase 06]: Round C coverage gate override (approved deferral, 06-CONTEXT D-38): MAC-03, MAC-05, MAC-06 and the 12 decisions D-02, D-03, D-06, D-10, D-12, D-15, D-17, D-26, D-28, D-30, D-43, D-46 belong to Rounds D–F, not dropped; MAC-02 and D-53..D-57 are covered
- [Phase 06]: 06-29: the dead login item on the hosted Intel images stays open: 9 of 24 first registrations dead over six runs, none in the last one
- [Phase 06]: 06-30: every probe check writes its facts to ROUND_C_PARTIAL as it gets them, so a killed or crashed check still leaves its line in round-c.jsonl
- [Phase 06]: 06-30: round-c-video covered and capture take the path of tone.mp4; the covering program stays cover half|full <seconds>
- [Phase 06]: 06-31: CEF 156 starts on the four hosted images from a side bundle whose helper app holds a copy of the program; libVLC 3.0.24 draws there only with a software renderer interposed (06-PROBE.md, Round C verdict)
- [Phase 06]: 06-31: stop A answered by D-58 (go on with sucrose-wallpaper://); macOS asked about the local network at CEF's first start on the arm64 images, most probably through AsyncDns, not proven (06-36, 06-37)
- [Phase 06]: D-081 (06-32): WebViewLive means the OS web view on every OS (EngineId::OsWebView, WKWebView on macOS); stored names and wire forms unchanged
- [Phase 06]: 06-32: a libmpv or libVLC file without code for this processor is no build (Mach-O header, nothing loaded); an arm64e slice does not count; an unknown header never counts as lacking
- [Phase 06]: 06-33: CEF and libVLC on macOS are the makers' own builds pinned by SHA256; a dmg is opened on a Mac only; one helper app, Sucrose Helper, whose program is a copy of sucrose (D-082)
- [Phase 06]: 06-33: the libVLC loader searches no folder on macOS until 06-44, although fetch-engines places the files beside the programs
- [Phase 06]: 06-34: macOS engine caches are keyed by runner image and engines.toml; a failed CEF or libVLC fetch skips nothing and fails the leg in a last step; engine_tests is short on macos-26-intel only
- [Phase 06]: 06-35: the macOS service and renderers make their application object as SucroseApplication, with CEF's three protocols declared by name; an object of another class is kept and reported at error level
- [Phase 06]: 06-35: the CEF framework is looked for in two fixed places beside the program and loaded once per process by absolute path; a helper looks three folders up
- [Phase 06]: 06-35: CEF_DOWNLOAD_URL is no web address, so a build without the fetched dist downloads nothing and names the fetch command
- [Phase 06]: 06-36: on macOS Sucrose turns MediaRouter and AsyncDns off and sets alternate_error_pages.enabled to false, so CEF itself raises no local network question (most probable cause, not proven)
- [Phase 06]: 06-36: a user switch Sucrose sets or drops for CEF on macOS is left out however it is written (case, leading dashes, =value)
- [Phase 06]: 06-36: the macOS start waits up to 30 s, pumping, for CEF's context before it makes the browser; the external message pump is entered through PumpGuard only
- [Phase 06]: D-083: CEF on macOS is a child view of the surface with one helper app and the mock keychain; Sucrose.app carries the framework versioned, a helper without an execute bit counts as missing (06-37)
- [Phase 06]: 06-37 push 2 (CI run 51703266066): CEF plays Web, Gif, Video and Url on the three hosted Macs and a Web theme from Sucrose.app; YouTube is real Mac only (error 150, bot check); no local network question, which supports AsyncDns as the cause
- [Phase 06]: 06-38: WKWebView pages come from sucrose-wallpaper:// through the planner and resolver of the other web engines; Sucrose's own YouTube page is the one exception, loaded under its https address (c_webkit_youtube met the D-57 (4) rule), and a reload of that address loads the document again instead of asking the network
- [Phase 06]: 06-38: the SucroseAudioData error of Neo Matrix-1 in the WKWebView probe is read from the theme as a user agent matter (it defines the function only for a user agent starting with Sucrose), not a WebKit difference; 06-39's customUserAgent gives it; not run on Windows
- [Phase 06]: 06-39: WKWebView data store identifier reaches NSUUID as text (the byte helpers fail objc2 encoding checks in debug builds); a store object is made before dataStoreForIdentifier
- [Phase 06]: 06-39: CLAUDE.md crate list not edited by the executor; adding -engine-webkit to it needs the maintainer (WINDOWS.md 14)
- [Phase 06]: 06-40: on macOS a new debugging port is asked about without the WKWebView wallpapers (WKWebView has no port; the note under the field says so)
- [Phase 06]: 06-40: the Hardware Acceleration line shows when a type set to WKWebView is offered WKWebView by the report
- [Phase 06]: 06-40: a gpui-component Button takes no accessible description but its tooltip, and an element without a role is not in the accessibility tree; the inspector reason sits on a group around the disabled button
- [Phase 06]: 06-41: D-084, WKWebView on macOS (custom scheme, a store per data folder, mute inside the page); run 51744907037 is its record
- [Phase 06]: 06-41: WKWebView cannot reach into YouTube's player frame, so YouTube's own controls are not hidden there (deferred-items, RM-77)
- [Phase 06]: 06-41: the Portal picture with the WKWebView row is retaken by the next macOS run (scroll distance fixed in 6e21d26d, not yet run)
- [Phase 06]: 06-42: AVFoundation loops with AVPlayerLooper (363 ms at worst against the seek's 688 ms on the images); no wrap is claimed gapless
- [Phase 06]: 06-42: objc2-av-foundation without its objc2-core-media feature; timebase, duration and seek are declared by hand so that Cargo.lock holds only the two named packages
- [Phase 06]: D-085: the built-in video player of macOS is AVFoundation; a file it cannot decode plays with the next engine (D-048 amended)
- [Phase 06]: VideoToolbox is asked about AV1 only for an AV1 file, so no other video makes the service load it
- [Phase 06]: The Video Player row of macOS shows the built-in status line while Built-in is chosen and ready, so that text is seen
- [Phase 06]: 06-44: on macOS libVLC's own volume gets the cube root of the level (libVLC cubes it; D-047 amended), a picture counts only with a video output (8 s, then a failed start), and app-bundle keeps VideoLAN's signatures where they verify
- [Phase 06]: 06-45: the built-in GIF renderer on macOS is a Core Animation layer over the shared decoder and pump (D-086); frames follow the view in backing pixels
- [Phase 06]: 06-46: a GIF on libVLC gets the FFmpeg demuxer, software decoding and :no-avcodec-dr on every OS (maintainer, 2026-12-25; differs from the C# app, whose options have the direct-rendering fault)
- [Phase 06]: 06-46: libVLC draws on the hosted Macs only with Apple's software renderer that test code inserts; a normal start there fails after 8 s, so libVLC on accelerated OpenGL stays a real-Mac row (RM-68)
- [Phase 06]: D-087: covered web pages on macOS rest by themselves; a process holds an NSProcessInfo activity while its wallpaper moves, with no effect claimed (06-47)
- [Phase 06]: 06-47: push 5 prints a covered timer's gaps with and without the activity; with no difference, 06-48 offers the maintainer to leave the call out or keep it for a real Mac
- [Phase 06]: 06-49: Web Inspector stays English in every translation (Apple's Safari developer help has no localized name); built-in follows each file's engine label
- [Phase 06]: 06-50: the sixteen Round C texts are translated in all 24 languages and the awaited-translation filter is gone, so a new Portal key without its translations fails the xtask locale test again
- [Phase 06]: 06-50: Web Inspector stays English and Built-in keeps each file's engine label; Safari menu names follow Apple's guide pages of each language
- [Phase 06]: 06-48: the NSProcessInfo activity of D-087 stays until the real-Mac session measures it (RM-91) and goes then if it changes nothing
- [Phase 06]: 06-48: on the hosted Macs mpv and libVLC draw in software and are judged by their clocks, not by equal pictures
- [Phase 06]: 06-51: MAC-02 is not marked; 50 of 66 rows of the Round C proof table say real Mac only (run 51911142716, D-01, D-38)
- [Phase 06]: 06-51: macOS looks at a black capture three times before a Heavy pause stays at Light; Windows keeps one look (D-044)
- [Phase 06]: 06-52: the probe apps' executables are named after their bundle (ProbeD.app/Contents/MacOS/ProbeD); the follow-up taps run the way that heard the tone
- [Phase 06]: 06-52: the round_d step limits add up to 44 of the job's 60 minutes, so 06-53 and 06-54 keep theirs within about 15
- [Phase 06]: [06-53]: Round D input probe is one program bundled as ProbeI.app and ProbeE.app, so their permission rows never reach ProbeD.app
- [Phase 06]: [06-53]: The step limits of round_d (89 min) exceed its job limit of 60; the limits only bound a hung step, the real time is expected far under 60
- [Phase 06]: [06-54]: Round D probe verdict (runs 51989344290 and 51997365085): no stop M, S or T; the third look (run 52011350663) shows that the Finder names the desktop once it has the focus (after a drag on it, not after a short posted click), so the precise focus way of D-13 is offered (06-68)
- [Phase 06]: [06-54]: d_focus_live=yes rests on the posted com.apple.accessibility.api (row alone: no); 06-69 Task 1 starts, a real Mac shows that the System Settings switch brings it
- [Phase 06]: 06-55: on macOS MemoryUsed is internal minus purgeable plus wired plus compressed pages; the virtual figures add the swap file that exists now (D-64 (9))
- [Phase 06]: 06-55: the macOS memory, date and processor readers and the eight freed service tests run first at push 2 (06-58); MAC-03 stays open until 06-75
- [Phase 06]: 06-56: the GPU load on macOS is the whole device's utilization a driver reports; without one of the three key names there is no load, never a 0
- [Phase 06]: 06-56: a Mac battery whose health IOKit does not tell has an empty Status, not Degraded (D-002)
- [Phase 06]: 06-56: Bios ReleaseDate is empty on Apple silicon, where the plan names no source for it
- [Phase 06]: A stored network adapter of a Mac is found by its BSD name under the label of today, which is then saved (06-57, D-088)
- [Phase 06]: macOS ping does not read ICMP errors: the echo times out and takes the TCP connect (06-57, D-088)
- [Phase 06]: 06-59: macOS's silent rule needs no permission; Sucrose's own sound is told by process tree, responsible program and WebKit's processes, and the alert sound is the bundle id systemsoundserverd
- [Phase 06]: 06-59: every Core Audio read of the rule runs in one BoundedRead with a 2 s limit, so a call that hangs never holds the scan or the main loop
- [Phase 06]: 06-60: macOS's spectrum comes from one Core Audio process tap of every program (D-089); one Core Audio thread per process does every call and nothing waits for it
- [Phase 06]: 06-60: a real-time audio callback only stores atomics; the visualizer runs on the supervising thread
- [Phase 06]: 06-61: no second look on macOS (d_tap_writeback is same): a permission given in System Settings counts after Sucrose is opened again, and no tap is built while it is refused; a child-process preflight is proposed, not built
- [Phase 06]: 06-61: rust.yml writes the runner permission row before the system data tests, whose page listens
- [Phase 06]: 06-58: Parsec is matched by the end of its path, because a part of macOS is named parsecd (changes the word of D-64 (3))
- [Phase 06]: 06-58: the log names a session 'incoming Screen Sharing session', apart from the list entry of Apple's viewer; an unreadable connection table is 'not known', never 'no session'
- [Phase 06]: 06-58: open for the maintainer, nothing decided: RustDesk, AnyDesk, TeamViewer on the Remote list and vmware-vmx as a root process (06-58-SUMMARY)
- [Phase 06]: 06-63: now playing on macOS is mediaremote-adapter alone, pinned by commit and SHA256, built by xtask on a Mac and bundled (D-091); clang and codesign first run at push 4
- [Phase 06]: 06-62: a permission macOS has not given shows as one note with a button to its pane, as a banner and on the page it belongs to (D-090); the sound of Round D ran on the three hosted Macs in run 53074863886 (push 3)
- [Phase 06]: 06-64: the media reader's test is asked a second time before the way counts as closed (D-091), and the hub then leaves it until the Audio group is released
- [Phase 06]: 06-64: a TIFF cover of macOS is encoded anew as JPEG or PNG, and the app's helper bundle ids count as Sucrose itself (D-64 (8))
- [Phase 06]: 06-65: the place of a mouse event on macOS is the pointer when the monitor handles it (NSEvent.mouseLocation), as on Windows; whether a button is held comes from the events alone
- [Phase 06]: 06-65: a release repeats the click count of its press, so the CEF host keeps each button's count beside HeldButtons and ClickCounter
- [Phase 06]: 06-66: the wheel of a CEF page on macOS goes through the page's own view as an NSEvent, because the pinned CEF loses what its browser host is given
- [Phase 06]: 06-66: each package is checked by itself for both Apple targets before a push, because the workspace build hides a dependency feature that only another package turns on
- [Phase 06]: 06-67: a held key arrives as repeated presses with event.repeat false on both engines, as on Windows
- [Phase 06]: 06-67: the page's keyboard focus is given again whenever its view is no longer the first responder, checked at each key
- [Phase 06]: 06-67: the wait for macOS's answer about Input Monitoring ends early on a grant only
- [Phase 06]: 06-67: the surface window takes a key the page did not take, so WebKit's resend of it sounds no alert
- [Phase 06]: 06-67: a focused password field of a wallpaper page is expected to turn macOS's secure input on; no small fix, a real-Mac row of 06-69 looks at it
- [Phase 06]: 06-68: the keys start Web and Url wallpapers again on both web engines only; Sucrose's own pages take no keys
- [Phase 06]: 06-68: only an AXScrollArea is the desktop and only an AXWindow is a window of the Finder; any other answer leaves the guess
- [Phase 06]: 06-68: the focus tests give the desktop the focus with a short drag, because a posted click does not on the runner images
- [Phase 06]: 06-68: d_keys_live is stale, so a running Sucrose may not read a grant; the restart then comes only with its next start
- [Phase 06]: 06-69: Both web engines get a key as one NSEvent of their page's view: the pinned CEF loses a key that its browser host is given
- [Phase 06]: 06-69: The texts about typing speak of Sucrose itself, not of the wallpaper that gets the keys
- [Phase 06]: 06-70: The made-up device switch is handed to CEF without a value; with the value 1 Chromium makes no fake camera
- [Phase 06]: 06-70: The input step keeps its 35 minutes; with the three tests it is estimated at under 25, not measured
- [Phase 06]: 06-70: D-093: every page may ask for the microphone and the camera; the screen stays refused
- [Phase 06]: 06-71: The service looks only where the OS asks a person for permissions, so Windows and Linux call nothing and log nothing
- [Phase 06]: 06-71: Renderers that start the same address together share one look
- [Phase 06]: 06-71: A number a browser would read as an IPv4 address in another form (2130706433, 192.168.1) is not taken for a name without a dot
- [Phase 06]: 06-71: The toast has no title: 06-UI-SPEC gives one sentence
- [Phase 06]: 06-73: System Audio Recording Only stays English inside the language's quotation marks: none of the Apple pages read names that list, in any language
- [Phase 06]: 06-73: Names come from the macOS 15 version of Apple's Desktop & Dock page, because the current version renames the setting the English note names
- [Phase 06]: 06-73: The Japanese word rule of the Portal's tests takes 画面共有 out before it looks for 画面, as it already does for the Windows names of two screens
- [Phase 06]: 06-74: System Audio Recording Only stays English inside the language's quotation marks: none of the Apple pages read names that list, in any language
- [Phase 06]: 06-74: The Turkish texts write Sucrose'nin, the inflection of the C# app's Turkish texts that the Portal's tests require; macOS's three questions follow (d91a8f77)
- [Phase 06]: 06-74: The Turkish review list holds only the 14 keys of this round; the older Turkish texts the maintainer approved stay unmarked
- [Phase 06]: 06-72: D-67, the maintainer keeps the microphone for web wallpapers: on a Mac whose sound output has an input too, macOS asks for it at the first sound of mpv, libVLC, the built-in player or CEF, and the text of the question says so
- [Phase 06]: 06-72: WKWebView's screen is closed by WebKit's switch alone and by Sucrose's script, which also runs in the empty document of a frame (CI run 53229126560)
- [Phase 06]: 06-72: The macOS jobs refuse Sucrose.app the microphone before the first app test and keep "Click wallpaper to reveal desktop" off from their start; either one left open can spoil every later test of the job
- [Phase 06]: 06-75: MAC-03 stays Pending: 25 of the 26 rows of the proof table of Round D need a real Mac for something; run 53282671280 (commit 564c16ba) is green on all ten jobs
- [Phase 06]: 06-75: A looping sound that lost its length on macOS 15 is left to play; Sucrose's script ends only seeks without an end and a round that is overdue, and every restart waits for the end of the seek (D-084)
- [Phase 06]: 06-75: The engine evidence of a Mac job is uploaded before macOS is asked about its display, and no such question is waited for without a limit

### Pending Todos

- [Phase 4]: (maintainer, 2026-11-29, Round D planning) The WebView2 software decode of the 4K60 VP9 video-clip fixture (VpxVideoDecoder, about half of the frames dropped; see Blockers/Concerns) is not part of Round D: run it as a separate /gsd-debug.
- [Phase 4]: Small tasks after the 04-37 debug batch (asked by the maintainer on 2026-11-27):
  - DONE 2026-11-27 (quick 261127-uos, bd84d9af..93e3f099; D-040): (a) D9 + D10: give the persistent web profile to the primary monitor (the D9 decision, amends 04-CONTEXT D-33) and fix the slot-1 WebView2 profile folder that is still locked after a quick switch (os error 32)
  - DONE 2026-11-27 (quick 261127-uot, 5de6cf69..e54c0523; maintainer saw the FLAC cover, 3145928 -> 167404 chars, 768x768): (b) 04-29 album art over the 2 MiB blob cap: re-encode (downscale) the art so it fits under BLOB_MAX instead of replacing it with an empty ThumbnailString; the cap stays. Seen in a real run on 2026-11-27 (audio-bars-silent maintainer check, both engines): while a local FLAC track played, the cover did not show; the service logged "the album art is too large for the renderer, the page gets none size=3145928" at each page start (10 times, 5 on WebView2 and 5 on CEF), i.e. 3.0 MiB of base64 for about 2.25 MiB of art, and no thumbnail read error
  - DONE 2026-11-27 (quick 261127-uou, 72e4b592..7b0f4abd; cargo test --workspace passes with DISPLAY9 attached): (c) apps/sucrose/tests/portal.rs desktop tests that assume one monitor: count the `engine started` lines per renderer slot, so they pass with several monitors
  - DONE 2026-11-27 (quick 261127-uov, faf94eb8..a4048b8f; PROTOCOL_VERSION 11): (d) General.UserAgent applied on both web engines as the legacy app does (CefSettings.UserAgent, CoreWebView2.Settings.UserAgent; default `Sucrose/2.4 (Windows NT 10.0; Wallpaper Engine) SucroseWebKit`); the docs/FEATURES.md YouTube row says Not yet
  - DONE 2026-11-28 (quick 261128-0du, cd43de7e..9e5c67e6; Engine.WebViewSmartScreen, PROTOCOL_VERSION 12, PORTAL_PROTOCOL_VERSION 8; maintainer saw the switch and the WebView2-only prompt): (e) WebView2 SmartScreen setting per D-041 (the maintainer's decision on 2026-11-27: the user chooses, off by default; webview2-browser-exit-slow): planned key `Engine.WebViewSmartScreen` (boolean, default false; a migrated, missing or non-boolean value reads false), a toggle on the Wallpaper page under the WebView2 engine row, the restart prompt as for Allow invalid certificates (only WebView2 wallpapers restart); on, Sucrose's own WebView2 switches leave `msSmartScreenProtection` out; BROWSER_EXIT_WAIT stays 1 s (D-041 says why); when it lands, rename the test args_webview2_always_runs_without_smartscreen_and_cef_never_gets_the_switch and update the docs/FEATURES.md Web and web-data rows
- [Phase 4]: (maintainer, 2026-12-02, debug cef-first-start-black-delay, verdict F) The user docs and the setup (sucrose-setup) should suggest an antivirus exclusion for the Sucrose install folder: an active antivirus (Kaspersky measured) working on the CEF files makes the first CEF start after a build, an update or a long pause show 5-12 s of black. No user-facing doc exists yet; add the hint when one does. Options A (keep the previous picture until the first paint) and B (hide the CEF window until the first paint) stay possible later.
- [Phase 5]: (resolved 2026-12-15 at Round E planning: ported as legacy in 05-84 and D-065, removed by the uninstaller in 05-90) (maintainer decision, from 05-18 A10) Carry over the legacy elevated `powercfg /requestsoverride` for the web engines or not. A10 (2026-12-04, informational) measured with Stay Awake off and a looping web video with sound: CEF (the release `sucrose.exe`) and WebView2 (`msedgewebview2.exe`) each hold DISPLAY "Video Wake Lock" and EXECUTION "Playing audio", which is the condition 05-RESEARCH A10 named. Port it (an explicit elevated action through a typed verb, the uninstaller removes exactly the overrides Sucrose wrote; 05-RESEARCH A10) or drop it (a `docs/DECISIONS.md` entry, the Stay awake row part ➖). The maintainer's upstream threads: cefsharp/CefSharp discussions 4996, MicrosoftEdge/WebView2Feedback issues 4957 and discussions 4956. DESK-11 stays Complete; the `docs/FEATURES.md` Stay awake row stays 🟨 until the decision.

- DONE 2026-12-05 [All phases]: (maintainer, 2026-12-05, ci-cache-review after quick 261205-cbx) After the first develop-rust run with 64281ee9 has logged "Cache saved with key: cef-dist-v1-Windows-<arch>-..." on all three CEF legs and a second run hit it exactly (Drop and Save skipped): (1) DONE 2026-12-05: run 47487300147 saved cef-dist-v1 on all three legs and its re-run hit it exactly (Drop and Save skipped); the 5b465b1d migration-source caches were already gone, and the restore-keys fallback was dropped (fast task, with (3)); (2) DONE 2026-12-05 (quick 261205-di3, e6e643e6): the "Keep only the pinned toolchain" step runs before Swatinem/rust-cache on all six check legs; run 47491788611 logged "rustup 1.29.3, pinned channel 1.99.0" and a single 1.99.0 line under rust-cache's "Rust Versions:" on every leg, built cold once ("No cache found") and saved new keys, and run 47494605298 restored them with "full match: true" on all six legs; the old c4032292 Rust caches are gone (four evicted by GitHub, the last two Linux ones deleted with the maintainer's approval); (3) DONE 2026-12-05: cef-dist-vN pointer comments in xtask/src/fetch_engines.rs. Mirror: not set up (maintainer, 2026-12-05, after the read-only cef-mirror-options research): the CEF CDN still serves every Windows build back to 2016 and the three pinned 156.0.31 URLs answer 200 with the pinned sizes, so CEF is not at risk; shinchiro keeps only the last 30 libmpv releases, so when 20261111 is pruned (about 28 upstream releases after 2026-12-05) the libmpv pins in xtask/engines.toml move to a newer release (url and sha256, then one playback check). The engines.toml line 6 comment ("the upstream release disappears after a few weeks") holds for libmpv only; correct it with the next engines.toml edit, since editing that file alone re-keys the CEF cache.

### Blockers/Concerns

- [Phase 2]: G-02-7 is an accepted limitation (D-031), not a fix: 02-UAT.md keeps it failed; the cause of the one ~90 s UAT episode is not established
- [Phase 2]: 7 info-level review findings stay open (IN-19 … IN-23, IN-26, IN-27 in 02-REVIEW-DISPOSITION.md)
- [Phase 3]: 16 info-level review findings stay open (03-REVIEW-DISPOSITION.md); touches a success criterion
- [Phase 3]: RESOLVED 2026-11-29 (/gsd-debug, `.planning/debug/resolved/portal-editor-memory-not-freed.md`): the Portal's "invalid window handle" ERROR lines (0x80070578 / 0x80040102) at window closes (six at the main window close, first seen in 03-37) and the 04-56 finding that the Portal kept memory after editor use. Cause: the Portal let the OS destroy its windows, and gpui-pre-windows 0.3.12 revokes the drag-and-drop target only when GPUI drops the window afterwards; the revoke failed and OLE kept the window's state, renderer and atlas (11.6 MB of video memory per closed editor). Fix 3b47c91a: every close goes through apps/sucrose-portal/src/close.rs (hidden, then removed through GPUI; the Portal's own window is hidden and the app quits with it alive), new Platform::hide_window. Maintainer run 2026-11-29 (release build of the fix, editor closed by X, Alt+F4 and Escape, then the main window): working set 114 MB before, 118 MB after, no ERROR line. Not reproduced: how much of the 04-56 excess (+152 MB working set, +352 MB private after 29 minutes of mixed use) came from other activity. Accepted residual (maintainer 2026-11-29): the dependency's vsync thread can still log one "invalid window handle" line on an editor close (2 of 30 measured); reported upstream (https://github.com/zed-industries/zed/issues/66369#issuecomment-7249032233); re-check when gpui-pre-windows is updated.
- [Phase 5]: RESOLVED 2026-12-17: DESK-10 (lock screen) is Complete by 05-122 (live playback through the DLL, D-068 and D-069; Sandbox F1..F8 on 26100 and the PC part P1..P3 on 26300); the WR-07 Off-with-Sync fix was confirmed on the PC in 05-UAT test 20
- [Phase 5]: STOR-01 and FMT-05 depend on D-022 (deferred); use the existing v8 endpoints until the API rewrite
- [Phase 5]: RESOLVED: the update signing key scheme is Ed25519 (D-063)
- [Phase 6]: No Apple Developer ID yet (D-025); macOS packages stay unsigned, manual tests need a real Mac
- [Phase 6]: RESOLVED in Round B (06-13: five attach and drop cycles leave one window; 06-24, D-080: the endpoint files are renewed and a lost socket is bound again; the run of more than three days is RM-34). Was, Round A for Round B: macOS may clean unused files out of the per-user temp folder (/var/folders/.../T), which would take the socket and the lock file of a long-running service (06-04; unverified: check it, then touch both files regularly or choose another folder within the 103-byte limit); count the process's windows over several attach and drop cycles of the surface (deferred-items.md)
- [Phase 6]: Round A, for the real-Mac session: accelerated OpenGL, VideoToolbox decoding (hwdec=no in CI), a backing scale above 1, several displays, macOS 14.x and the desktop level over a real wallpaper picture were not observed; the renderer log there must show neither "Audio device underrun" nor "Audio/Video desynchronisation", which the software renderer of the CI runners causes
- [Phase 7]: On Linux the endpoint name still takes the user name from USERNAME/USER (06-04), so a service and a Portal started with different values would not meet
- [Phase 7]: Linux package formats are decided in Phase 7
- [All phases]: Measure RAM/CPU of user-visible changes in release builds; record notable numbers in `docs/MEASUREMENTS.md`
- [Phase 4]: RESOLVED 2026-11-26 (/gsd-debug, `.planning/debug/resolved/cef-close-shutdown-dialog.md`): the Windows "Shut Down Windows" dialog after every CEF theme switch (04-20 run). Cause: our CEF life span handler kept the default DoClose, so CEF posted WM_CLOSE to the browser's top-level ancestor, which under the desktop surface is Progman; the close then timed out after 5 s and the renderer crashed in cef::shutdown (0xffff7003). Fix: DoClose answers 1 for the wallpaper browser and the renderer destroys the browser window itself. Maintainer run 2026-11-26: no dialog, 14 of 14 CEF closes in 4-28 ms, every CEF renderer exit code 0. The 04-20 slice-1 check still needs its gap-closure re-run.
- [Phase 4]: RESOLVED 2026-11-27 (/gsd-debug, `.planning/debug/resolved/cef-web-themes-stuck-loading.md`): the CEF GPU process crashing 3 times at every start (concern since the 04-20 checkpoint), the 04-20 CORS-like error of Test Sucrose API, 04-37 D1 (CEF Web themes stuck on loading), D4 (CEF seek fixture video), the CEF half of D6 (url-input black on CEF) and Music Tunnel misbehaving on CEF. Causes: sucrose.exe had no Windows 10 compatibility manifest (CEF's GPU process is the same executable and crashed, so no page got WebGL); Chrome dropped --disable-web-security because --user-data-dir was not on the CEF command line; the CEF scheme handler did not implement Skip, so every Range starting past byte 0 failed. Fix a0e22d9a: build.rs has the MSVC linker embed the manifest (/MANIFEST:EMBED, no build dependency), the CEF browser process gets --user-data-dir set to its profile folder, the scheme handler implements Skip. Maintainer run 2026-11-27: themes open, the seek video reaches the middle of the clip, url-input and Music Tunnel render on CEF, "GPU process exited" 0 times. Still open: D2 (white border), D8 (audio bars), the WebView2 mouse half of D6. 04-38 measurements must use a build with this fix (a0e22d9a or later): CEF now renders on the GPU, and the 04-21 M3 CEF row was taken in software rendering after the GPU crashes.
- [Phase 4]: RESOLVED 2026-11-27 (/gsd-debug, `.planning/debug/resolved/webview2-certs-video-input.md`): 04-37 D3 (WebView2 certs frame after Allow invalid certificates), D5 (WebView2 video-clip page black) and the WebView2 half of D6 (url-input no mouse reaction). Causes: WebView2 accepted bad certificates only through ServerCertificateErrorDetected/ALWAYS_ALLOW, which holds each allowed request about 10 s (the frame appeared 10-21 s after a start); VideoContent.html was ported with a doctype (standards mode), so the built-in scale call's body transform collapsed the position:fixed video to 0 px (on CEF too); input was posted to Chrome_WidgetWin_0, WebView2's host window in our own process, instead of its Chrome_WidgetWin_1 child (and url-input only draws while dragging). Fixes: cf8f7d6a --ignore-certificate-errors when the setting is on (as CEF), 44758204 html,body{height:100%} in VideoContent.html, 747bbf92 input goes to the Chrome_WidgetWin_1 child. Maintainer run 2026-11-27 (release 747bbf92): D3, D5 and D6 confirmed.
- [Phase 4]: RESOLVED 2026-11-27 (/gsd-debug, `.planning/debug/resolved/web-loading-white-border.md`): 04-37 D2 (white border at the screen edges while a Web theme loads). Cause, CEF only (every CEF wallpaper: Web, URL, YouTube and the generated pages): the CEF browser window was created visible around Chromium's widget window Chrome_WidgetWin_1, which has WS_THICKFRAME; Windows painted the classic 7 px sizing frame of that child into the layered desktop surface (at creation and again on later non-client messages), and nothing painted over it until the GPU process presented the page's first frame, 1-3 s later. WebView2's windows have no sizing frame and showed in the probe; the WebView2 half of the report is explained by the CEF YouTube wallpapers that ran between the WebView2 Web themes in the 04-37 run (YouTube stayed on CEF). Fix 6c6d9a3c: the browser window is created hidden, WS_THICKFRAME is taken off the widget (SWP_FRAMECHANGED), then the window is shown with SW_SHOWNOACTIVATE. Desktop probe: 0 framed captures in 12 CEF starts after the fix, framed captures again on revert. Maintainer run 2026-11-27 (release build of the fix, Web, URL and YouTube on CEF, then WebView2): no frame on CEF and on WebView2.
- [Phase 4]: RESOLVED 2026-11-27 (/gsd-debug, `.planning/debug/resolved/youtube-player-ui-visible.md`): 04-37 D7 (YouTube player UI, title, play/pause and bottom UI, visible on both engines). Cause: YouTube's embed now draws its controls (title and channel, previous/play-pause/next, share, More videos, logo, time, progress bar, end screen) in a layer next to the player (#player-controls, #bottom-sheet-wrapper, outside #movie_player) and shows it for 5-8 s at every start, on resume after a pause and around the end of a video; the legacy hideIframeElement, ported verbatim, only hides the inside of #movie_player; YouTube also resets that layer's inline style while it starts. Not the user agent and not frame access (the frame is reachable on both engines). Fix adfb0922: the page also hides every element beside the path from #movie_player up to the frame's body (inline display:!important plus a data-sucrose-hidden mark hidden by the injected style sheet), runs the pass at once and after every change, and skips it while the frame has no player yet. Maintainer run 2026-11-27 18:55 (release adfb0922, Showcase YouTube themes, CEF then WebView2): "hiç bir şey görünmedi ... webview2 de sorunsuz" (nothing showed on CEF, no problems on WebView2); captions and pause were not tested by the maintainer and were machine-verified on both engines (per-animation-frame monitor in the player frame: 0 frames with UI during the Light pause and resume, a player-API pause and play, the end of the video and the loop restart, while a positive control showed YouTube's layer on resume and at the end; captions on through the caption property stay visible over the video inside #movie_player, with 0 frames of other UI). Follow-up not part of D7: General.UserAgent is not applied by the Rust web engines yet (Pending Todos).
- [Phase 4]: RESOLVED 2026-11-27 (/gsd-debug, `.planning/debug/resolved/keyboard-input-doubled.md`): 04-37 D11 (one key press reacts twice, both web engines). Cause: the desktop surface is a child window of Progman, so Windows gives the renderer's thread, explorer's desktop thread and (WebView2) the browser's widget thread one shared input state; once Chromium's widget holds its keyboard focus (CEF takes it at navigation, a forwarded click can give it on either engine), Windows delivers the real keystroke to the page while the desktop is in front, and the renderer posted its raw-input copy on top. Fix 6fb2c103: a key is posted only while the keyboard focus of the foreground window's thread is not inside the renderer's surface (GetGUIThreadInfo + IsChild); mouse forwarding unchanged. Maintainer run 2026-11-27 on the release build of the fix: one step per press on CEF and on WebView2, and a read-only page probe counted exactly one keydown and one keyup per press on both. Follow-ups D12 and D13 below.
- [Phase 4]: RESOLVED 2026-11-27 (/gsd-debug, `.planning/debug/resolved/cef-start-steals-focus.md`): 04-37 D12 (CEF takes the foreground at wallpaper start). Cause: CEF focused and activated its own widget twice while the wallpaper browser was made: CreateHostWindow shows Chromium's widget with Widget::Show, which without WS_EX_NOACTIVATE in the window info uses SW_SHOWNORMAL, SetForegroundWindow and SetFocus, and LoadMainFrameURL asks OnSetFocus(FOCUS_SOURCE_NAVIGATION), which calls ::SetFocus when no focus handler cancels it; the surface shares explorer's desktop input state, so that took the desktop's keyboard focus and activated Progman, and when the new renderer was allowed to set the foreground the user's window lost it. The port had dropped the two defaults of the legacy CefSharp.Wpf.HwndHost control. Fix d860631f: the window info has WS_EX_NOACTIVATE and a focus handler cancels the navigation focus of the wallpaper browser (popups and System requests keep CEF's default); the page gets the focus from the first forwarded click. Probe: the desktop focus moved at a start on the pre-fix build and with the focus handler alone, never with the full fix. Maintainer run 2026-11-27 21:24 +03 (release build of the fix, Notepad in front): Notepad kept the foreground and its focus through the start, and after one click on the desktop a read-only page probe counted exactly one keydown and one keyup per press (D11 still holds). Docs: 06421720 corrects the FEATURES.md Web row (the legacy CEF engine was the windowed CefSharp.Wpf.HwndHost control, not off-screen).
- [Phase 4]: RESOLVED 2026-11-27 (/gsd-debug, `.planning/debug/resolved/audio-bars-silent.md`): 04-37 D8 (audio bars silent in Music Tunnel and the audio fixture on both engines, now playing unconfirmed). Not a code defect: the 04-37 B5 step named Music Tunnel as a bars theme, and the maintainer tried Music Tunnel and Neomorphic Music Player, which draw no spectrum at all (they only read the media-session fields, in the C# app too); the audio fixture, which draws Data, was never opened in B5. The spectrum and now-playing path works on both engines (CDP probe on the release build aceee813: SucroseAudioData about 10 times a second, Data/DataLeft/DataRight 128 values in [0,1] that follow the music and fall to 0 after a pause; title, artist and a data-URL cover in the fixture, Neomorphic and Music Tunnel; Ray Music Visualizer animates). Maintainer run 2026-11-27 21:49 +03 (Portal, WebView2 then CEF, own music): the bars move with the music, now playing is visible, CEF the same as WebView2. The 04-37 B5 step mapping must use Ray Music Visualizer or the audio fixture for the bars and Music Tunnel or Neomorphic Music Player for now playing (Music Tunnel has no bars by design); WAPI-05 and WAPI-06 can be re-proven with that mapping in the B5 re-run. The fixture's peak (max of Data) reaching 1.000 is the clamp at full scale, as in the legacy visualizer, not a parity gap; the missing cover of a local FLAC track in that run was the blob cap of Pending Todos (b). No code change.
- [Phase 4]: RESOLVED 2026-11-27 (/gsd-debug, `.planning/debug/resolved/webview2-browser-exit-slow.md`): the 04-37 D10 follow-up (quick 261127-uos: a closed WebView2 renderer's browser process sometimes took about 6.2 s to exit, so with the wait of c1ac7f05 a Web theme switch on WebView2 took about 7 s and the exit wait needed an 8 s bound instead of the planned 1 s). Cause: Edge SmartScreen, on by default in the WebView2 browser: on a profile folder that was never used (every ephemeral folder at every start, the persistent one on its first run) the first navigation sends a SmartScreen URL check, and a controller close while that check is in flight holds the browser's tear-down about 6.3 s (probe: 4 of 4 such closes slow with SmartScreen on, 0 of 26 with it off). Fix e747c7be: Sucrose's own WebView2 switches add `disable-features=msSmartScreenProtection` (D-041, Accepted 2026-11-27 by the maintainer: off by default, the user may turn it on), BROWSER_EXIT_WAIT back to 1 s; closes exit in 0.21-0.25 s, a switch on two monitors takes 0.82-0.94 s (release build), new desktop test a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once (fails with the switch removed). Resolved on machine evidence; the visual check (fast Web theme switching with DISPLAY9 attached, about 1 s per switch on both monitors) is pending in the combined maintainer session at the end of the quick batch. The setting that turns SmartScreen on is Pending Todos (e).
- [Phase 4]: 04-37 maintainer run (2026-11-27) found D1-D9, for /gsd-debug (details in 04-37-SUMMARY.md): D1 CEF Web themes stuck on loading; D2 white border at the screen edges on some Web themes (both engines); D3 WebView2 certs frame still fails after Allow invalid certificates + Restart now; D4 CEF seek fixture video never visible; D5 WebView2 video-clip page black; D6 url-input black on CEF and no mouse reaction on WebView2; D7 YouTube player UI (title, play/pause, bottom UI) visible on both engines; D8 audio bars silent in Music Tunnel and audio on both engines, now playing unconfirmed; D9 (D-33 design) the first renderer to start takes the persistent web profile, so the primary monitor can run ephemeral (decided 2026-11-27: the primary monitor gets it; to build with D10, the slot-1 WebView2 profile folder still locked after a quick switch, os error 32); D11 keyboard input reacts twice to one key press, engine not yet known (reported 2026-11-27 18:2x +03 during the D2 check, after the run). TYPE-03, TYPE-04, TYPE-05, ENG-02, ENG-03, WAPI-05, WAPI-06 and WAPI-08 stay open for /gsd-verify-work. Status 2026-11-27: D1, D4 and the CEF half of D6 resolved by cef-web-themes-stuck-loading, D3, D5 and the WebView2 half of D6 by webview2-certs-video-input, D2 by web-loading-white-border, D7 by youtube-player-ui-visible, D11 by keyboard-input-doubled (6fb2c103), D12 (CEF takes the foreground at wallpaper start) by cef-start-steals-focus (d860631f), D8 by audio-bars-silent (not a code defect: the B5 step named themes without bars) (see above); D9, D10 and D13 (rare duplicate mousedowns) stay open.
- [Phase 4]: RESOLVED 2026-12-02 (/gsd-debug, `.planning/debug/resolved/web-duplicate-mousedown.md`): 04-37 D13 (a left click sometimes reached a Web wallpaper as two mousedowns, seen 2026-11-27 in the keyboard-input-doubled probe). Cause: the desktop surface shares the shell's input queue and mouse capture (D11 layout); the renderer posted its copy of a press before explorer's desktop thread had read the real press, Chromium's widget took the capture for the copy, and Windows then routed the still unread real press to the widget as well: one raw LEFT_DOWN, two page presses 0.5-1.1 ms apart (the second with detail 2) and a dblclick, only on a click after a pause (pre-fix maintainer run on 34f0a4c3: WebView2 3 of 20 clicks, CEF 1 of 5; the same mouse gave 20 clean clicks in Edge, so not a bouncing switch). Fix f32f21d6: DesktopSurface::wait_for_shell_press holds a forwarded press until GetKeyState on the renderer thread shows the shell has read the real one, at most 50 ms (SHELL_PRESS_LIMIT), only for a press over a window of the shell's desktop thread while no window holds the capture; releases, moves, the wheel and keys are not held. Maintainer run 2026-12-02 on the release build: CEF 21 and WebView2 20 desktop presses, each one mousedown with detail 1, no down after down and no dblclick, every press posted after the shell read it (1.07-4.25 ms), no timeout. Follow-ups D14 and D15 below.
- [Phase 4]: RESOLVED 2026-12-02 (/gsd-debug, `.planning/debug/resolved/taskbar-click-reaches-page.md`): D14 (found 2026-12-02 in the web-duplicate-mousedown probe, pre-fix CEF round: a click on DISPLAY1's taskbar while Progman was the foreground window opened File Explorer and the page received the click too). Cause: forwarding never asked which window receives the real press: should_forward posted every button event inside the monitor rectangle while the cached foreground (InputDesktop, kept 1 s) was the desktop (the legacy C# app the same). Fix ad6d2a68 (the maintainer's choice A2): with InputDesktop on a press is forwarded only when the window under the cursor has a desktop root (Progman or WorkerW; WindowFromPoint + GetAncestor(GA_ROOT)), its release kept back with it (input::PressGate); with InputDesktop off every click is forwarded as in the legacy app (CR-02). Its maintainer run (2026-12-02, both engines) kept the taskbar clicks from the page and found one lone release per engine: a desktop press right after a taskbar click dropped on the 1 s foreground answer, whose release came after the answer turned to the desktop (pre-existing since 04-19, legacy too). Fix ec5e4a56 (the maintainer's option A): with InputDesktop on a release is forwarded only when its press was. Maintainer runs on the release build of ec5e4a56: both engines with short clicks, then CEF with two desktop presses held 4.1 s and 3.8 s right after a taskbar click (the case that gave the lone release, certain with a hold over 1 s): no taskbar click and no lone release reached the page, page mousedown = mouseup = click = forwarded desktop presses, D13 (one mousedown with detail 1, read back) and D15 (keyboard back) on every forwarded press. Recorded as a change from legacy in the docs/FEATURES.md mouse/keyboard row.
- [Phase 4]: RESOLVED 2026-12-02 (/gsd-debug, `.planning/debug/resolved/click-focus-goes-to-desktop.md`): D15 (found 2026-12-02 in the web-duplicate-mousedown fix run: since the D13 fix a forwarded click left the keyboard focus and the mouse capture with the shell's desktop icons window). Cause: since f32f21d6 the shell reads the real press before the page gets its copy, and its icons window (SysListView32) then handles it like a plain desktop click, calling SetFocus (4.2-9.3 ms) and SetCapture (6.2-11.5 ms after the raw press) after Chromium's widget took both for the copy, so it wins both in the shared input queue; CEF focuses its widget again at the posted release by itself, WebView2 did not (focus with the icons window after 20 of 21 releases), so real keys after a click selected desktop icons while the renderer also posted copies. Fix 9635f8ac (the maintainer's option B): the desktop keeps handling the press; at the posted release of the primary button (swapped buttons followed) of a press the shell read, the renderer calls Engine::focus_page (sucrose_platform::input::KeyboardBack decides): WebView2 ICoreWebView2Controller::MoveFocus(PROGRAMMATIC) queued behind the release, skipped in a Heavy pause; CEF and the Application engine keep the default no-op; the secondary button keeps the keyboard with the desktop. Maintainer run 2026-12-02 on the release build (per engine 5 clicks, the letter A three times, 2 drags on the DISPLAY1 desktop): the shared keyboard focus inside the surface 50 ms after the release and before the next press on 7 of 7 forwarded presses per engine, raw A 3 = page KeyA 3 with no other key, D13 still clean (no dblclick, no down after down). The predicted selection box during drags was not seen: the icons window held the capture through all four drags and took a second capture 74-115 ms into each, but the translucent selection rectangle is off on that machine and three of the four drags were near-straight lines, so whether the desktop draws it over a Web wallpaper is not settled. Residual: on WebView2 a page that kept the focus through the press sees a blur and a focus 13 ms apart at the release (1 of 7). D14 was not changed by this fix (resolved later by taskbar-click-reaches-page, above).
- [Phase 4]: Open (found 2026-12-02 in debug taskbar-click-reaches-page, for /gsd-quick): sucrose-platform does not build for Linux or macOS since 723b3a35 (feat(04-78)): lib.rs re-exports `imp::AppProcess`, and unsupported.rs has the stub, but os_linux.rs and os_macos.rs leave AppProcess out of their `unsupported` re-export lists. Seen with cargo check -p sucrose-platform in Docker (rust image, stable 1.100.1); with AppProcess added to both lists the crate checks clean. Windows is not affected. Details in deferred-items.md.
- [All phases]: RESOLVED 2026-12-05 (/gsd-debug, `.planning/debug/resolved/windows-ci-red-05-18-f2.md`): CI `rust.yml` on develop-rust red on Windows (05-18 F2): run 47389014646 at 39c1aa24 (the 05-17 completion commit) failed the three Windows Test legs (x86_64 and aarch64: `use_plays_a_web_theme` and `an_engine_change_restarts_the_running_wallpaper_on_the_engine_chosen` in apps/sucrose/tests/portal.rs, WebView2 started where CEF was expected; i686: `data_hub::tests::the_system_sampler_reads_bios_and_motherboard_once_and_keeps_them_until_released`), and run 47465463502 at 2967355b failed the two portal tests on all three Windows legs. Cause of the portal failures: Swatinem/rust-cache strips the files at the root of `target/<profile>` before it saves, so the CEF runtime files that cef-dll-sys's build script copied next to the executables are never cached while its build output is; a run that restores both the Rust cache and the CEF dist cache does not rerun that build script, so CEF is Missing and Web falls back to WebView2 (the Rust cache key had changed through `exp/LockScreen/Sucrose.LockScreenSpike/.cargo/config.toml`). Fixes: ecd0a6fc (`cargo xtask fetch-engines --engine cef` places the CEF runtime next to `target/debug`, `target/release` and `target/<triple>/<profile>` on every call, and rust.yml runs it on every CEF job), a4f10bd3 (the two CEF portal tests fail naming why CEF is not ready instead of a WebView2 mismatch), 149e7bd1 (the BIOS/motherboard test names the failing group and its WMI error; that i686 failure's cause is not proven, a COM security race was ruled out by a probe). Proof: run 47478931003 attempt 2, after the c4032292 Windows Rust caches were deleted before the push so that the re-run restored both caches with cef-dll-sys fresh (the red-run shape): every job green; on all three Windows legs `full match: true`, a CEF dist cache hit, the CEF runtime placed by xtask (240 files, 239 on i686, 0 already there), no cef-dll-sys build, the two CEF portal tests and the BIOS test ok. FND-01 and FND-02 (Phase 1) hold again on the Windows legs. Before this: green at run 47364557523 (2a57ef89, 2026-12-04) and at run 46989991190 (b6e5f8e1, 2026-12-02, every job: fmt, deny, Ubuntu x64/ARM, macOS, Windows ARM, Windows x64 and Windows x86 with CEF), after being red from 2026-11-22 (fixes: quick 261202-p5l, debug sessions ci-windows-graphic-group-test, service-restart-test-flaky, ci-windows-pages-crlf / D-051 and macos-signals-tick-test-flaky, quick 261202-vo0, 261202-x4n, 261203-12b and 261203-1st / D-052). CEF on Windows x86 depends on the Taiizor/cef-rs fork until upstream PR tauri-apps/cef-rs#531 is released (D-052).
- [All phases]: RESOLVED 2026-12-05 (/gsd-debug, `.planning/debug/resolved/i686-webview2-exit-wait-flaky.md`; CI run 47494605298 on 670e8b8a, all 8 jobs green, both switching tests ok on every leg): the Windows i686 failure of `switching_web_themes_on_webview2_closes_each_renderer_cleanly` at apps/sucrose/tests/portal.rs:1607 (run 47478931003 attempt 1 `elapsed_ms=1519`, run 47487300147 attempt 2 `elapsed_ms=1517`, against BROWSER_EXIT_WAIT 1.5 s; 2 of 9 i686 runs, 0 of 9 on x86_64 and aarch64). Cause (AND-gate): CPU contention of about 1.3-1.5 s on the 4-vCPU runner right after the test's first close holds the WebView2 browser's shutdown (exit = contention + 0.1-0.25 s by probe; the 32-bit host is not slower), so the host logs D-040's documented late-exit WARN, and the test failed on every WARN. Fix f4959af7 (maintainer's option A; no product change, D-040 and the bound unchanged): the test allows only D-040's late-exit WARN and still fails on a retry, a missing profile folder, a renderer on another profile kind than it wanted or any other WARN, with a unit test over the two recorded CI failure logs; probe numbers in docs/MEASUREMENTS.md. Was the open observation left by windows-ci-red-05-18-f2.
- [Phase 4]: Open observation (04-37 D5 re-check, 2026-11-27): the 4K60 VP9 video-clip fixture decodes in software on WebView2 (VpxVideoDecoder, no platform decoder) and drops about 340 of 715 frames in 3 s; the maintainer sees a slight heaviness. Not part of D5; for the Round D performance work and the 04-38 measurement.
- 04-35: the CEF part is fixed (cef-web-themes-stuck-loading, 2026-11-27: Chrome dropped --disable-web-security without --user-data-dir; the player frame is reached on CEF now); the player UI that still showed on both engines was 04-37 D7, resolved by youtube-player-ui-visible (adfb0922)
- [Phase 5]: Arabic and Hebrew text reads backwards on Windows (found by the 05-03 review; docs/GPUI.md "Right-to-left (D-23)" limit 1). gpui-pre-windows 0.3.12 places the glyphs of a right-to-left run in logical order from the left (`DrawGlyphRun` ignores the run's bidi level). Layout mirroring works; the text itself is unreadable. Per a read-only study of 2026-12-03: the fix is merged upstream (Zed PR #67281) but is in no published gpui-pre-windows yet (newest 0.3.15), and the gpui-kit release that will carry it needs Rust 1.100 or newer (workspace pin 1.99.0). Decided by the maintainer on 2026-12-06: the upgrade path (skip gpui-kit 0.12; Rust 1.100.1 then gpui-kit 0.13 as plan 05-21 at the Round A/B boundary, behind a release gate); no pinned fork, no workaround inside the Portal. UI-06 is not marked Complete while this limit is open (05-18); the A2 isolate capture and the Arabic and Hebrew eye checks wait for it.
- [Phase 5]: 05-18 maintainer run (2026-12-04) found, details in 05-18-SUMMARY.md: F1 (DESK-09, W2) the Windows slideshow was not turned off: fixed in cdd456cb (debug session desk-09-slideshow-not-disabled, resolved 2026-12-05): `BackgroundType` is written by Windows Settings, not by the shell, so the old check still read a slideshow that the per-monitor set had ended, refused the toggle and set the pictures again at every later check; the slideshow state is now the shell's (`IDesktopWallpaper::GetStatus` DSS_SLIDESHOW or `GetSlideshow` images) and `BackgroundType` only rules a slideshow out. The Windows Slideshow toggle passed its human-verify run on the real desktop with the release build of cdd456cb (one monitor, a slideshow made in Settings, Settings closed). The Background Image apply with Disable Windows slideshow ticked and a job that finds an active slideshow while the Windows Slideshow row is already on both passed on the real desktop in quick 261205-743, so DESK-09 is Complete by case 1 (05-18 addendum, 2026-12-05). Still unrun on the real desktop: two monitors with a slideshow made in Settings (Settings reverts Slideshow to Picture while the virtual DISPLAY9 is attached), the platform's per-monitor slideshow loop over two attached monitors (the loop of cdd456cb has not run over two attached monitors on the real desktop and no fake runs it; the pre-fix loop ran in 05-18 W2 with both monitors attached, at 19:25:02 and 19:25:09 with an API-made slideshow, its per-monitor steps not logged, and it failed at the BackgroundType check), a slideshow made through `IDesktopWallpaper::SetSlideshow` (the 05-18 state) and RP-3 (an apply with the box unticked); they stay recorded in docs/FEATURES.md; F2 Windows CI red: resolved 2026-12-05 by the debug session windows-ci-red-05-18-f2 (above); F3 (TRAY-02 parity) with the Portal main window closed, tray Customize also opened the Portal main window next to the properties editor (the legacy tray opened only the property window): fixed in quick 261205-f1y (a1c2f6f5, 2ebf5b47): the service starts that Portal with `--editor-only`, its main window opens hidden (Windows only, `Capabilities::hidden_window_start`), closing the editor ends it, tray Open/Settings/a launcher start show the main window; maintainer check passed 2026-12-05 (TRAY-02 status unchanged); F4 a tray Close Wallpaper made each slot log `the monitor is gone, closing its renderer`: fixed in the same quick task, a tray Close logs `the wallpaper was closed from the tray, closing its renderer` per slot and a Remove Wallpaper its own line, a monitor removal keeps its line (placement-change closes still use it); W1 side effect (normal Windows behaviour, no Sucrose defect, per the debug session): after a restore `HKCU\Control Panel\Desktop\WallPaper` names the shell's `Themes\TranscodedWallpaper` instead of the original file (both monitors show the saved picture's content); plan defects for later checkpoint plans: U7 must set `General.AppVisible=true` (the migrated scratch settings carry false, so the tray module stays off), U4 must run `stay_awake_holds_while_a_wallpaper_plays` with `--ignored`, and the `video-clip` fixture's 16-byte placeholder `clip.mp4` cannot play; the A10 result is a pending maintainer decision (Pending Todos); UI-06 waits for limit 1 (above).
- [Phase 5]: RESOLVED 2026-12-08 (/gsd-debug, `.planning/debug/resolved/store-category-order-bytewise.md`): 05-33 D1 (store categories sorted by code point, ç/ş after z in Turkish; 13 of 25 languages wrong). Cause: `sort_by_cached_key(to_lowercase)` in store/sidebar.rs, and the same code point sort in the Library Name sort (sucrose-core library.rs), where the legacy app compared with the UI culture. Fix 47a7c566: sucrose-core `collation` module on `icu_collator =2.4.1` (D-057, the maintainer chose option A, scope sidebar + library); portal exe +1.27 MB; the maintainer confirmed the Turkish sidebar order ("Sıra doğru").
- [Phase 5]: RESOLVED 2026-12-08 (/gsd-debug, `.planning/debug/resolved/store-card-english-theme-text.md`): 05-33 D2 (store cards English in a Turkish UI). Cause: `display_title`/`display_description` in sucrose-core library.rs matched Localization against a Phase 3 placeholder `CURRENT_LANGUAGE = "EN"`, so store cards, library cards and the Name sort never used the UI language (49 of 630 cached store themes carry TR texts). Fix 4547b7eb: the helpers take the UI language (`i18n::applied_locale()`), store cards keep every language's texts and follow a live switch; the maintainer confirmed ("Türkçe görünüyor"). An accidental card click during the check installed a theme into the scratch library only (telemetry off, no Download post).
- [Phase 5]: RESOLVED 2026-12-08 (/gsd-debug, `.planning/debug/resolved/rtl-final-period-wrong-end.md`): 05-33 A2 / docs/GPUI.md limit 2 (final period of an Arabic or Hebrew sentence at the right end). Cause: GPUI lays each line out with DirectWrite as an LTR paragraph, and DirectWrite ignores the isolates U+2066..U+2069 (measured with a DirectWrite probe). Fix efe584f9: `theme::bidi_wrap` writes embeddings (RLE/LRE ... PDF), first-strong pick by the first letter; Windows text-system test guards it; the maintainer saw the period at the left in Arabic ("Solda"). New open limit 8: wrapped RTL text shows its lines in reverse order.
- [Phase 5]: RESOLVED 2026-12-08 (/gsd-debug, `.planning/debug/resolved/store-service-memory-margin.md`): 05-33 M4 (service +10.8 MB after `store worker stopped`, bound 10 MB). No leak: Rust live heap returns to its value byte for byte; the margin is the NT heap keeping freed pages pinned by long-lived OS network blocks, one-time OS network/crypto state and the pages of 12 network/TLS DLLs; the 05-33 delta was also confounded by non-store service work. Fix 782edd6c (D-058, maintainer chose option A and kept it after the numbers: "Kalsın"): the sucrose.exe manifest selects the Windows segment heap; store-only M4 +9.0..10.6 → +5.6..6.2 MB, mpv and CEF renderers unchanged within noise; WebView2, libVLC, MF, GIF and 4K not measured. Measurement trap: the first two network runs of a fresh build fault in every DLL page (about +60 MB, likely the antivirus).
- [Phase 5]: RESOLVED 2026-12-08 (/gsd-debug, `.planning/debug/resolved/rtl-wrapped-lines-reversed.md`): docs/GPUI.md limit 8 (a wrapped Arabic or Hebrew text showed its lines in reverse order, the end of the sentence first). Cause: gpui-pre 0.3.16 (pinned by gpui-kit 0.13.0) cuts the one-line layout into lines by glyph x from the visual left (`compute_wrap_boundaries`) and paints the parts top to bottom. Fix 06d482e6 (route B1, D-059, maintainer choice): the root `[patch.crates-io]` takes gpui-pre from the public fork https://github.com/Taiizor/gpui-pre rev 9778a594 (the crates.io 0.3.16 crate plus Zed PR #67197 adapted, created by the orchestrator with the maintainer's approval); `deny.toml` allow-git and `.claude/rules/cargo.md` updated; guard `theme::tests::rtl_the_windows_text_system_wraps_a_sentence_with_its_first_words_on_the_first_line` (red on the published crate, green with the patch). Release captures in AR and HE match the Edge `dir="rtl"` reference line for line; workspace tests 3382/0, clippy, fmt and cargo deny (Linux container) green. Not run: macOS/Linux text systems, caret/selection in wrapped RTL text, a mid-word Arabic cut. Exit: drop the patch when gpui-kit pins a gpui-pre with the fix. Upstream comment on Zed PR #67197 drafted, posting waits for the maintainer.
- [Phase 5]: RESOLVED 2026-12-10 (/gsd-debug, `.planning/debug/resolved/classic-restore-library-empty.md`): 05-75 R7 (SVC-08, Library.Location empty after a classic restore; a scratch service under SUCROSE_DATA_DIR then used the real `%APPDATA%\Sucrose\Library`). Cause: an empty location (the C# default, the Library folder of the data folder) was resolved against `legacy_data_dir()`, which ignores SUCROSE_DATA_DIR, in the service and the Portal; the writers were right. Fix 613739b0: both resolve against `paths::data_dir()`; a first-start migration into another data folder stores the C# library by its path (`keep_legacy_library`), so a normal install is unchanged. Guard `a_restore_or_a_reset_keeps_the_library_of_the_data_folder` (classic, reset, zip). R7 re-check at /gsd-verify-work.
- [Phase 5]: RESOLVED 2026-12-10 (/gsd-debug, `.planning/debug/resolved/gpui-panic-logged-twice.md`): 05-75 G1 (a Portal panic logged twice). Cause: GPUI runs tasks and window events inside gpui-pre-windows' `extern "system"` window procedure with no `catch_unwind` in release, so Rust raises "panic in a function that cannot unwind" and calls the hook again; the service/renderer hook also wrote a second crash report. Fix 89f7b8ab: `crash_report::panic_kind` recognizes Rust's abort texts only after a panic in the same process; both hooks log one INFO line for it and skip `panicked`, the report and the hand-over. Guards: two child-process tests panicking inside an `extern "C"` fn under the real hooks; a release crash-test run showed one ERROR line and one dialog.
- [Phase 5]: RESOLVED 2026-12-10 (/gsd-debug, `.planning/debug/resolved/tray-tooltip-notice-missing.md`): 05-75 R9 (no service-notice line in the tray tooltip). Cause: not the OS limit; `notices::tooltip_with_notice` dropped the notice whenever lead + " · " + notice passed 127 UTF-16 units, and the notice translations (34..101 units) leave too little room for any real status line. Fix f5b184ca: a status line is cut with "…" so the notice stays whole; a rule line stays whole and the notice is cut only when both cannot fit (el, pl). Guards `the_r9_tooltip_in_turkish_carries_the_service_notice` and `the_notice_line_reaches_the_tray_tooltip_in_every_language` (25 languages). The maintainer checked both tooltips on the release build in Turkish ("tamam").
- [Phase 5]: RESOLVED 2026-12-16 (/gsd-debug, `.planning/debug/resolved/system-ops-busy-report-race.md`): CI red on one Windows leg of the 2b4f95a2 and b6aac288 runs (apps/sucrose/tests/portal.rs system_backup_reset_and_restore_round_trip, Failed(Busy) instead of Failed(Other) at :6476). Cause, pre-existing since 05-67/05-68: the system, theme and store workers handed a job's last answer to the service loop before clearing the busy state the loop's gates read, so a request the Portal sent right after the answer could be refused Busy; separately, the loop's self-sent Reset event held no busy state, so a request handled before the reset was applied was not Busy. Fix 8475c9d6 + 00a2cfea: `apps/sucrose/src/busy.rs` (BusyCount/BusyHold); the hold travels with the last answer (and with the Reset event) and ends on the loop after the answer is sent and the result applied. Maintainer choices: all three workers in scope, the Reset gap fixed in the same session (a request before the reset is applied is now Busy, as SVC-08 says). Guards: 9 deterministic unit tests (busy, system_ops, theme_ops, store_ops, service), workspace 4233 passed / 0 failed; CI run 49704256592 on 02ec9223 green on every leg, the three tests ok on all three Windows legs.
- [Phase 5]: RESOLVED 2026-12-16 (/gsd-debug, `.planning/debug/resolved/update-window-outlives-close.md`): the 05-UAT 2026-12-16 machine finding (the compact Update window's process outlived the close for an update, so the setup waited its full 10 s STOP_WAIT and then terminated it). Cause C1 (fixed): Close Applications (tray Exit and the setup's CloseForUpdate) counted the Portal as gone when its connection ended, but every Portal ends its connection the moment it reads the Close, before its window has quit, so the service exited 1 ms after the Close and its 2 s CLOSE_TIMER fallback never ran. Fix afb405ac: the service watches the closing Portal's process (`portal-exit` thread, sucrose_platform::install::wait_gone) and only its end or the 2 s grace completes the Portal's part; the compact window logs "the service is stopping, closing the Update window" and "the Update window ended". Guards: apps/sucrose/tests/portal.rs the_setup_close_waits_for_the_portal_process_not_for_its_connection (red on the old code) and three lifecycle.rs unit tests; the ignored desktop test the_update_window_ends_with_sucrose_when_the_setup_asks_it_to_close on an update-trial release build passed on the maintainer's machine (window gone 53 ms, service 125 ms after the request, nothing left; run by the orchestrator, no clicks). Open (C2): why the compact window itself stayed alive for 10 s in the Sandbox (Installing state) is not identified (static read found nothing; the local run was in the Failed state); the setup now waits at most about 2 s, and the next Sandbox update run's Portal log shows where the window stops.
- [Phase 5]: RESOLVED 2026-12-16 (/gsd-debug, `.planning/debug/resolved/lock-end-not-observed.md`): 05-114 C-a FAIL (end not observed) on E3 GIF and E4 video with sound, and Status.json end null on all three live locks (the maintainer's "Düzelt"). Cause: the DLL saw the unlock only on a UI-thread tick that made a XAML call (a frame write or the once-a-second scan) and through 2 s / 30 s / 5 s waits, while LogonUI removes its XAML, hides and destroys its window within about 2 ms and then ends; only the 33 ms H.264 frames caught it; Session::end_kind() was while the images were gone. Fix 9e637951 (the status records the end at the images-went-away line) and e871d00b (a liveness probe at every tick and every other UI-thread message, a tick every 10 ms, a WH_CALLWNDPROC hook for the window's WM_DESTROY and hide). Run 3 in the Sandbox (DLL 74987ba3, 2026-12-16 22:12-22:18Z): C-a PASS on E2, E3, E4, end=quiet on all three, every check PASS (05-114-SUMMARY.md addendum).

- [Phase 5 → first signed release]: ROADMAP backlog 999.1 (the retention period and deletion procedure in .github/PRIVACY_POLICY.md lines 42-43; the installer's consent page embeds the file) and 999.2 (the first tag run of release.yml with --require-signed, the signature check and the lock screen DLL key parity, T-05-331, WR-14). Also before release-signing: paste the SignPath binaries-artifact configuration again from docs/RELEASE.md (it now lists sucrose_lockscreen.dll); build the release with the K1 keys (the 05-98 packages had an empty RELEASE_KEYS); an Authenticode-signed DLL has never run under LogonUI. The next push that changes release.yml starts a SignPath test-signing request (D-064).
- [Phase 5]: RESOLVED 2026-12-17 (quick 261217-quu, f64d9178, 4ff8471e, d8de148d): the two load-sensitive tests. power_override a_request_logs_its_verb_and_never_waits_for_the_prompt lost its log line when another test thread reached the callsite first (tracing-core cached it as never; 1 in 300 loaded runs locally, 0 in 300 after); every scoped log capture of the sucrose unit tests now goes through crate::test_log::with_subscriber, which installs a process-wide interest guard. portal.rs:278 and the other positive exit waits use EXIT_TIMEOUT (10 s); the exit itself measured 0.007-0.121 s under load (the CI i686 failure was not reproduced locally). CI proof waits for the next push. The same gate saw sucrose-platform memory_detail_counts_live_heap_blocks fail once under the full workspace test (passed 3/3 alone; load-sensitive since Phase 04, not routed yet).
- [Phase 5]: Open findings, not routed yet: from quick batch 261216-mop, a tray Check for Updates within 10 s of a Portal start shows no dialog (show_update_window's spawn_pending branch, 261216-mot); the renderer notice log line repeats the monitor (notices.rs ~171, 261216-mow); crates/sucrose-platform os_windows/install.rs tests::Scratch writes below the workspace target (261216-mov); the fork's check_debug_layer_available logs an empty-target ERROR in debug builds without the DXGI debug layer (261216-mor); other fresh-install WARNs (six "legacy setting file read as defaults" lines, "no wallpaper, the service waits in the tray", 261216-mos); why the setup window's close mark passed 05-UAT test 17 with one click is not explained by the code (261216-moq). From update-window-outlives-close (C2): why the compact Update window stayed alive for 10 s in the Sandbox (Installing state); the next Sandbox update run's Portal log shows where it stops, and the refused-adapter WARN of the fork (261216-mor) is still unseen on a real fallback. From 05-122: check-122.sh reads a log copy without comparing it with the lock time and races a running step file; the 'lock screen apply theme=' line names the dialog's card, not the theme the Sync rule resolved; on the PC the DLL logged 'unhook=Err(HRESULT 0x00000000)' after a lock; the desktop renderer restarts after each lock on the PC; VERIFIED_BUILDS is {26100} though live playback worked on 26300; one P2 LogonUI process left no DLL session in the copied log. From 05-UAT test 20: the Portal logs 'ERROR : unable to get cursor position: Erişim engellendi. (0x80070005)' with an empty target while the PC is locked.
- [Phase 5]: The maintainer deletes the two Round C test uploads and the three Round D UAT records on the store server.
- [Phase 6]: RESOLVED 2026-12-24 (/gsd-debug, `.planning/debug/resolved/macos-start-at-login-fails.md`; 2d26f3eb, 37423c13, 88604c53): 06-25 push 4, the fallback file of start at login was removed again by the next service. The file and the login item had one label. Proven on all three macOS legs in run 51434798707 by `a_login_item_that_starts_nothing_gives_way_to_the_file`; a real login is RM-36
- [Phase 6]: OPEN, watched (the maintainer's decision, 2026-12-23): launchd sometimes does not start the login item inside Sucrose.app on the hosted Intel images (7 of 16 attempts over four runs, 0 of 8 on macos-latest; seen again in run 51434798707 with the item's new label). Cause not known; the LaunchAgent file takes over and stays. Next look: a real Intel Mac (RM-35)
- [Phase 6]: FIXED 2026-12-24 (/gsd-debug, `.planning/debug/resolved/http-upload-conn-reset-flaky.md`; 8f13541e, tests only): `upload_refuses_what_the_server_refuses` failed once on macos-15-intel, most likely because the test server closed a connection that was silent for 5 s (the server's part is proven, the stall on the runner is not). The macOS confirmation comes with push 5 (06-29). Known limitation accepted by the maintainer: an upload that the server refuses before it has read the whole file loses the refusal (06 deferred-items.md)
- [Phase 6]: the next push also starts macos-probe.yml once (xtask/data/macos-probe/RoundBApp.swift is in its path filter); it is no gate, but it takes macOS runners beside push 5
- Push 5 of Round D ended red on two legs after its three allowed runs (run 53174266354; 06-69-SUMMARY "Remaining failures"): macOS revealed the desktop under the pictures of the Portal (macos-26-intel), and a libmpv renderer hung at its end (macos-15-intel). Push 6 (run 53229126560) is green with both fixes in it; the cause of the second is not known (`.planning/debug/mpv-renderer-hangs-at-its-end.md`)
- RESOLVED 2027-01-02 (CI run 53282671280): looping sounds in WKWebView. WebKit leaves a player standing now and then, and on macOS 15 it also loses the length of a looping sound and may seek in it without an end; the script of Sucrose tells the two apart since 06-75 (`.planning/debug/resolved/webkit-loop-stands-still.md`, 06-PROBE.md)
- RESOLVED 2027-01-02, cause not proven: on macos-26-intel a WKWebView page and the Portal stopped drawing in some runs, most probably because macOS counted windows in view as covered; not reproduced by the probes, and gone in the three complete runs with "Click wallpaper to reveal desktop" off (53229126560, 53260748227, 53282671280; `.planning/debug/resolved/portal-window-stops-drawing.md`)
- [Phase 6]: OPEN: on macos-26-intel the posted mouse reached no renderer for some minutes in run 53308972802, so two mouse tests on CEF failed; they passed in the seven recorded runs before. The next one says more: a line in the renderer's log, the windows on screen and a picture (`.planning/debug/macos-26-intel-hears-no-mouse.md`)

### Quick Tasks Completed

| # | Description | Date | Commit | Directory |
|---|-------------|------|--------|-----------|
| 261122-723 | Target architectures (D-027): Windows x86/x64/ARM64, macOS universal, Linux x86_64/aarch64; CI matrix, docs, FND-02 | 2026-11-22 | 971149f4 | [261122-723-add-target-architecture-support-d-027-wi](./quick/261122-723-add-target-architecture-support-d-027-wi/) |
| 2 | Shorten the COVERAGE.md no-integration reason to under 200 chars so the phase 03 api-coverage verify:pre gate passes | 2026-11-25 | d33531f2 | — |
| 261127-uos | 04-37 D9+D10: persistent web profile on the primary monitor; WebView2 profile folder lock after a quick switch | 2026-11-27 | 93e3f099 | [261127-uos-04-37-d9-d10-give-the-persistent-web-profile-to-the-primary](./quick/261127-uos-04-37-d9-d10-give-the-persistent-web-profile-to-the-primary/) |
| 261127-uot | 04-29: album art over the 2 MiB blob cap is downscaled to fit instead of dropped | 2026-11-27 | e54c0523 | [261127-uot-04-29-album-art-over-the-2-mib-blob-max-is-re-encoded-or-dow](./quick/261127-uot-04-29-album-art-over-the-2-mib-blob-max-is-re-encoded-or-dow/) |
| 261127-uou | portal.rs desktop tests count engine starts per renderer slot (pass with DISPLAY9 attached) | 2026-11-27 | 7b0f4abd | [261127-uou-apps-sucrose-tests-portal-rs-real-desktop-tests-that-assume](./quick/261127-uou-apps-sucrose-tests-portal-rs-real-desktop-tests-that-assume/) |
| 261127-uov | General.UserAgent applied on CEF and WebView2 like the legacy app | 2026-11-27 | a4048b8f | [261127-uov-apply-the-general-useragent-setting-on-both-web-engines-cef](./quick/261127-uov-apply-the-general-useragent-setting-on-both-web-engines-cef/) |
| 261128-0du | (e) WebView2 SmartScreen setting per D-041: user-selectable, off by default, toggle under the WebView2 row | 2026-11-28 | 9e5c67e6 | [261128-0du-e-webview2-smartscreen-setting-per-d-041](./quick/261128-0du-e-webview2-smartscreen-setting-per-d-041/) |
| 261129-6zn | Neutral service log message for a renderer the service closed (no longer names the fullscreen app; 04-56 finding) | 2026-11-29 | fa01f613 | [261129-6zn-make-the-service-log-message-for-an-inte](./quick/261129-6zn-make-the-service-log-message-for-an-inte/) |
| 9 | Respawn log messages and closed-renderer comments no longer credit the fullscreen rule alone (follow-up of 261129-6zn; df9777bb, 2b1cf0d5) | 2026-11-29 | 2b1cf0d5 | — |
| 261201-s20 | 04-81 addendum: PERF-02 Complete after the maintainer's offline S7/S8 run | 2026-12-01 | a7c52a47 | [261201-s20-write-the-04-81-summary-addendum-that-ma](./quick/261201-s20-write-the-04-81-summary-addendum-that-ma/) |
| 261202-p5l | W-1: Linux and macOS build fixed (AppProcess re-export, cfg gates in sysinfo/cef, stub Drops); Linux clippy and tests green in Docker, macOS cross clippy for 14 crates | 2026-12-02 | 0def693e | [261202-p5l-fix-the-linux-and-macos-build-of-sucrose](./quick/261202-p5l-fix-the-linux-and-macos-build-of-sucrose/) |
| 261202-vo0 | CI: split windows-latest into parallel x86_64 and i686 jobs; keep the Rust and CEF caches warm (restore/save split, save after a successful test build) | 2026-12-02 | 5906b4f4 | [261202-vo0-ci-split-the-windows-latest-job-of-githu](./quick/261202-vo0-ci-split-the-windows-latest-job-of-githu/) |
| 261202-x4n | Fix the Windows x86 (i686) build: pointer-width SetWindowLongPtrW casts in sucrose-platform and a 32-bit-safe gpu test; workspace i686 clippy clean, i686 tests green except two CEF portal tests handed to 261203-0mu | 2026-12-03 | 9c949664 | [261202-x4n-fix-the-windows-x86-i686-pc-windows-msvc](./quick/261202-x4n-fix-the-windows-x86-i686-pc-windows-msvc/) |
| 261203-12b | Port 32-bit Windows (stdcall) support into the cef-rs fork Taiizor/cef-rs at cef-v156.7.0+156.0.31 (branch sucrose/cef-v156.7.0-i686, 66dbfff9): i686 wrappers complete, other targets byte-identical, i686 lib test passes | 2026-12-03 | 1a3762f7 | [261203-12b-port-32-bit-windows-stdcall-support-into](./quick/261203-12b-port-32-bit-windows-stdcall-support-into/) |
| 261203-1st | CEF on Windows x86 via the patched Taiizor/cef-rs fork ([patch.crates-io] 66dbfff9, deny allow-git), x86 VC++ key in the 32-bit view, CI i686 job with CEF, D-052; x64 and i686 suites 2628/0 | 2026-12-03 | 47d5d295 | [261203-1st-build-cef-for-windows-x86-with-the-patch](./quick/261203-1st-build-cef-for-windows-x86-with-the-patch/) |
| 16 | Correct the tanso license note: tanso is Apache-2.0 OR MIT like cef-rs, no license obstacle to the upstream cef-rs PR (D-052 correction line, 261203-12b SUMMARY) | 2026-12-03 | b6e5f8e1 | — |
| 261203-2uy | Prepare the upstream cef-rs PR branch feat/windows-x86-stdcall on Taiizor/cef-rs (ef9da370): 32-bit Windows stdcall port on dev 158, tests_shared example fix, windows-x86 CI job; PR draft for review, no PR opened | 2026-12-03 | df9121cf | [261203-2uy-prepare-the-upstream-cef-rs-pr-branch-in](./quick/261203-2uy-prepare-the-upstream-cef-rs-pr-branch-in/) |
| 18 | STATE.md: CI on develop-rust green again (run 46989991190, every job incl. Windows x86 with CEF); CI blocker and next step updated | 2026-12-03 | 7fa0f4b5 | — |
| 261205-743 | DESK-09 follow-up after the cdd456cb slideshow fix: STATE F1 and the 05-18 G6/W2 records corrected; real-desktop Background Image and Windows Slideshow row checks passed; DESK-09 Complete | 2026-12-05 | f506db2d | [261205-743-desk-09-follow-up-after-debug-desk-09-sl](./quick/261205-743-desk-09-follow-up-after-debug-desk-09-sl/) |
| 261205-cbx | CEF dist cache migration: cef-dist-v1 key (Codex) plus the reviewed CEF hunks, archive dropped before the save, docs/ARCHITECTURE.md | 2026-12-05 | 64281ee9 | [261205-cbx-cef-dist-cache-migration-in-github-workf](./quick/261205-cbx-cef-dist-cache-migration-in-github-workf/) |
| 21 | CEF cache cleanup: drop the cef-dist-v1 migration fallback, cef-dist-vN pointers in fetch_engines.rs | 2026-12-05 | b1af2922 | — |
| 261205-di3 | Keep only the pinned Rust toolchain on the CI runners before rust-cache (robust to rustup older and newer than 1.28), docs/ARCHITECTURE.md note | 2026-12-05 | e6e643e6 | [261205-di3-keep-only-the-pinned-rust-toolchain-on-t](./quick/261205-di3-keep-only-the-pinned-rust-toolchain-on-t/) |
| 261205-f1y | 05-18 F4 and F3: tray Close Wallpaper logs per slot as the user's close; tray Customize with the Portal closed shows only the properties editor (--editor-only) | 2026-12-05 | 2ebf5b47 | [261205-f1y-close-wallpaper-log-metni-f4-ve-tray-dek](./quick/261205-f1y-close-wallpaper-log-metni-f4-ve-tray-dek/) |
| 261208-jwh | Embed the missing icons/flag.svg asset of the store card's Report Theme item | 2026-12-08 | d6fbc26b | [261208-jwh-register-the-missing-icons-flag-svg-asse](./quick/261208-jwh-register-the-missing-icons-flag-svg-asse/) |
| 261208-jwm | Clear the cargo deny failures: serde_json 1.0.157 and pin-project-lite 0.2.19 | 2026-12-08 | 42444b6a | [261208-jwm-clear-the-cargo-deny-failures-advisories](./quick/261208-jwm-clear-the-cargo-deny-failures-advisories/) |
| 261208-prc | STOR-01, STOR-02 and STOR-03 Complete after the Round B UAT re-ran 05-33's B1, M1 and M4 (05-33 SUMMARY addendum, REQUIREMENTS, FEATURES, MEASUREMENTS) | 2026-12-08 | 6bba212b | [261208-prc-mark-stor-01-stor-02-and-stor-03-complet](./quick/261208-prc-mark-stor-01-stor-02-and-stor-03-complet/) |
| 261209-n5s | Mark THEM-05 Complete from the Round C UAT (05-54 addendum) | 2026-12-09 | 3dd5745a | [261209-n5s-mark-them-05-complete-from-the-round-c-u](./quick/261209-n5s-mark-them-05-complete-from-the-round-c-u/) |
| 261210-t6p | Mark SVC-05 and SVC-08 Complete by the Round D UAT; SVC-06 stays partial until the Round E Update post | 2026-12-15 | 78388ec3 | [261210-t6p-mark-svc-05-and-svc-08-complete-by-the-r](./quick/261210-t6p-mark-svc-05-and-svc-08-complete-by-the-r/) |
| 261216-moq | G-05-18: one click on the setup and uninstaller title-bar close marks closes the window; the maintainer's one-click check passed | 2026-12-16 | d71c1c15 | [261216-moq-g-05-18-a-single-click-on-the-uninstaller-window-s-title-bar](./quick/261216-moq-g-05-18-a-single-click-on-the-uninstaller-window-s-title-bar/) |
| 261216-mor | gpui-pre fork 9ee4df6e: a refused adapter logs a WARN with a target (ERROR only when none works); a Dialog that cannot be created re-enables its parent | 2026-12-16 | cd31e5eb | [261216-mor-gpui-pre-fork-log-the-recovered-first-adapter-direct3d-failu](./quick/261216-mor-gpui-pre-fork-log-the-recovered-first-adapter-direct3d-failu/) |
| 261216-mos | Fresh install: a missing library folder gives the Empty page and a DEBUG line instead of the Portal and cycling WARNs | 2026-12-16 | e3c38908 | [261216-mos-fresh-install-no-warn-from-the-portal-or-the-service-while-t](./quick/261216-mos-fresh-install-no-warn-from-the-portal-or-the-service-while-t/) |
| 261216-mot | One tray Check for Updates sends one request: the service's Update window shows its own check; an open Portal asks only when no check runs | 2026-12-16 | 49ec86bc | [261216-mot-one-manual-update-check-action-sends-one-request-today-a-sec](./quick/261216-mot-one-manual-update-check-action-sends-one-request-today-a-sec/) |
| 261216-mou | TestService::start_migrated writes quiet migrated settings (Update.Auto, consent switches, Discord off) before the service starts | 2026-12-16 | f5eabb64 | [261216-mou-ignored-desktop-tests-started-through-testservice-start-migr](./quick/261216-mou-ignored-desktop-tests-started-through-testservice-start-migr/) |
| 261216-mov | sucrose-setup consent tests use a per-process scratch folder below the temp folder (passes on a read-only checkout) | 2026-12-16 | 9fcbf1ae | [261216-mov-apps-sucrose-setup-consent-tests-use-a-per-process-scratch-f](./quick/261216-mov-apps-sucrose-setup-consent-tests-use-a-per-process-scratch-f/) |
| 261216-mow | The 'notice dismissed' log line writes kind once; 05-UI-SPEC states the shipped tooltip rule for the notice line | 2026-12-16 | 9c907c2b | [261216-mow-the-notice-dismissed-log-line-writes-kind-once-apps-sucrose](./quick/261216-mow-the-notice-dismissed-log-line-writes-kind-once-apps-sucrose/) |
| 261216-mox | Setup --update: a stop before the setup lock waits for the lock decision, so nothing starts beside another setup | 2026-12-16 | 1a60673f | [261216-mox-setup-a-stop-that-arrives-before-the-install-thread-takes-th](./quick/261216-mox-setup-a-stop-that-arrives-before-the-install-thread-takes-th/) |
| 261217-quu | Two load-sensitive tests hold under load: a process-wide tracing interest guard for every unit-test log capture, EXIT_TIMEOUT (10 s) for the portal exit waits | 2026-12-17 | d8de148d | [261217-quu-make-the-portal-rs-278-and-power-overrid](./quick/261217-quu-make-the-portal-rs-278-and-power-overrid/) |
| 261231-xbv | zbus 5.19.3 and 6.12.0 and zvariant 5.15.3 clear the cargo deny job (RUSTSEC-2026-0724, -0740, -0741) | 2027-01-01 | ee27a525 | [261231-xbv-clear-the-cargo-deny-failures-of-zbus-an](./quick/261231-xbv-clear-the-cargo-deny-failures-of-zbus-an/) |
| 22 | The answers to the end-of-round question of Round D (06-CONTEXT D-68): the three remote tools that wait in the background hold the Remote rule on macOS only while in use (D-094), the sentence about the missing sound stands once, a privacy draft, CLAUDE.md status | 2027-01-02 | da39cc4d | — |

## Deferred Items

Items acknowledged and deferred at milestone close, most recent first:

| Category | Item | Status | Deferred At | Milestone |
|----------|------|--------|-------------|-----------|
| *(none)* | | | | |

## Session Continuity

Last session: 2027-01-02T12:11:45.544Z
Stopped at: Completed 06-75-PLAN.md
Resume file: None
