---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 90
subsystem: docs
tags: [privacy, documentation-scrub, coverage-matrix, T-04-152]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: 04-89 (post-plan gate: cargo build ok, cargo test --workspace 2581 passed / 0 failed)
provides:
  - committed planning and docs files without a theme title, engine and loop setting values or the city value (T-04-152, Round B note)
  - corrected Threat Flags line in 04-71-SUMMARY.md
  - COVERAGE.md SetMuted row matching Player::set_muted, plus two rows for the libmpv option-info properties and RemoveScriptToExecuteOnDocumentCreated
affects: [04-SECURITY.md re-read of T-04-152 by /gsd-secure-phase 04]
actuals:
  tokens: 4500
  tasks: 2
  commits: 2
plan_head_before: 030845e6139488976e69ddc4af66f76e4c1f86e1
plan_head_after: 9f9f61e2bb97a1e6ebc323d5ec28c93c76001dcf
tech-stack:
  added: []
  patterns: ["derive a private value from git history into target/ and only count it; never print it"]
key-files:
  created: []
  modified:
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/04-71-SUMMARY.md
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/04-81-SUMMARY.md
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/04-21-SUMMARY.md
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md
    - .planning/phases/04-m3-engines-and-the-wallpaper-api/COVERAGE.md
    - .planning/debug/resolved/web-video-loop-on-after-end.md
    - docs/FEATURES.md
    - docs/MEASUREMENTS.md
key-decisions:
  - "The theme title is replaced by the theme's folder name and the engine, loop and city values are removed; git history keeps the earlier text (the maintainer's decision)"
requirements-completed: []
coverage:
  - id: D1
    description: "The theme title that 04-71-SUMMARY.md quoted is gone from 04-71-SUMMARY.md, docs/FEATURES.md, deferred-items.md, 04-81-SUMMARY.md and the resolved web-video-loop-on-after-end debug session; the engine and loop setting values are gone from 04-71-SUMMARY.md; the Threat Flags line is corrected"
    verification:
      - kind: other
        ref: "Task 1 automated verify command (title count over the five files 0, folder labels present, setting tokens 0, Corrected line present, FEATURES CRLF without final newline)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The city value is gone from docs/MEASUREMENTS.md and 04-21-SUMMARY.md, and the 04-21 theme title is gone from docs/MEASUREMENTS.md (its folder is named in four places)"
    verification:
      - kind: other
        ref: "Task 2 automated verify command (city count 0, title count 0, folder named at least four times, fixture 7.real.json unchanged, MEASUREMENTS CRLF)"
        status: pass
    human_judgment: false
  - id: D3
    description: "COVERAGE.md reads INTEGRATE for Media Foundation's SetMuted and carries the two new rows; the api-coverage gate passes; the 04-82 note in deferred-items.md has a fixed status"
    verification:
      - kind: other
        ref: "gsd_run check api-coverage.verify-pre .planning/phases/04-m3-engines-and-the-wallpaper-api (passed, 159 capabilities, 48 opt-out)"
        status: pass
    human_judgment: false
duration: 3min
completed: 2026-12-02
status: complete
---

# Phase 4 Plan 90: Documentation scrub (T-04-152) and the SetMuted coverage row Summary

**The committed planning and docs files no longer quote a theme title, engine and loop setting values or the maintainer's city value (folder names stand in), and COVERAGE.md's SetMuted row now says INTEGRATE like `Player::set_muted` does.**

## Performance

- **Duration:** 3 min
- **Started:** 2026-12-01T21:47:20Z
- **Completed:** 2026-12-01T21:50:00Z
- **Tasks:** 2
- **Files modified:** 8

## Accomplishments

- Task 1 (tracer): the theme title is replaced by the theme's folder name in 04-71-SUMMARY.md, docs/FEATURES.md, deferred-items.md, 04-81-SUMMARY.md and the resolved web-video-loop-on-after-end session (a log quote "playing <title>" became "playing" plus the folder name in parentheses). 04-71-SUMMARY.md line 130 no longer gives the engine values; the quoted engine and loop setting-change tokens (11 rows) became "engine change" and "Loop Mode change" with their times; rule and volume keys stay. Line 131's two names are labelled as a library folder and a Showcase theme folder. The Threat Flags line (311) is replaced by the "Corrected 2026-12-02 (04-90, T-04-152)" text.
- Task 2: the city value left docs/MEASUREMENTS.md (lines 19 and 46) and 04-21-SUMMARY.md (lines 95 and 102, the verbatim reply and its translation now carry "[city removed, T-04-152]"). The 04-21 theme title left docs/MEASUREMENTS.md lines 19, 21, 46 and 48; each now names the theme's library folder.
- COVERAGE.md: the Media Foundation SetMuted row reads INTEGRATE (D-045, D-048; Player::set_muted); two rows were added after the last row of the Round E table; the api-coverage gate passes. The 04-82 planning note in deferred-items.md has `status: fixed (04-90)`.

## Task Commits

1. **Task 1: tracer, title and settings values out of the planning and docs files** - `0cfb87a1` (docs)
2. **Task 2: city value, 04-21 title and the SetMuted row** - `9f9f61e2` (docs)

**Plan metadata:** the docs(04-90) close-out commit (this SUMMARY, STATE.md, ROADMAP.md).

The tracer gate: the Task 1 verify command is automated only; it was re-run after the edit and passed, so expansion to Task 2 went ahead.

## Files Created/Modified

- `.planning/phases/04-m3-engines-and-the-wallpaper-api/04-71-SUMMARY.md` - scrubbed, Threat Flags line corrected
- `.planning/phases/04-m3-engines-and-the-wallpaper-api/04-81-SUMMARY.md` - title replaced (line 363)
- `.planning/phases/04-m3-engines-and-the-wallpaper-api/04-21-SUMMARY.md` - city value removed (lines 95, 102)
- `.planning/debug/resolved/web-video-loop-on-after-end.md` - title replaced; staged with `git add -f` (the file was already tracked)
- `docs/FEATURES.md`, `docs/MEASUREMENTS.md` - folder names instead of titles, city value removed
- `.planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md` - title replaced, 04-82 note marked fixed
- `.planning/phases/04-m3-engines-and-the-wallpaper-api/COVERAGE.md` - SetMuted row corrected, two rows added

## Line endings

All edits were byte-exact (python3 on bytes), so no `cargo fmt` ran and no file needed CRLF restored: docs/FEATURES.md (CRLF, no final newline, both kept) and docs/MEASUREMENTS.md (CRLF) were checked with `git ls-files --eol` before and after; the `.planning` files stayed LF. No file was restored.

## Decisions Made

None beyond the plan; the replacement values are the folder names the plan fixed.

## Deviations from Plan

None - plan executed exactly as written. The plan's closing `cargo xtask ci` was not run: the orchestrator's note for this plan says it touches only docs and planning files and needs no build, and both tasks' verify commands passed as written.

## Other mentions found (by file and line only, not changed)

- `.planning/phases/04-m3-engines-and-the-wallpaper-api/04-71-SUMMARY.md` lines 419 and 420 name a theme as "Voxel Heat", which is the library folder name of line 131 without its numeric suffix, so it is folder-derived and was left.
- The 04-21 theme's title (the one removed from MEASUREMENTS) still appears in tracked files this plan may not edit: STATE.md (1), 04-20-SUMMARY.md (1), 04-38-PLAN.md (1), 04-38-SUMMARY.md (1), 04-39-SUMMARY.md (19 occurrences), 04-SECURITY.md (1), and the resolved debug sessions cef-web-themes-stuck-loading.md (1) and web-loading-white-border.md (2). The maintainer's confirmation of 2026-12-01 names only the files listed in this plan; widening it needs a decision.
- `crates/sucrose-core/tests/fixtures/properties/7.real.json` still holds the city value as the theme author's own default; unchanged by design.

## Issues Encountered

None.

## Threat Flags

None. T-04-196 (information disclosure, the plan's own register entry) is mitigated: git history keeps the earlier text, as the maintainer decided.

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

`/gsd-secure-phase 04` can re-read T-04-152 against 04-71-SUMMARY.md lines 130, 311 and 377-394 and docs/FEATURES.md. The other planning files listed above still carry the 04-21 theme title if the maintainer wants that scope widened. Scratch copies under target/ were deleted; nothing was started, so no process needed stopping.

## Self-Check: PASSED

- Commits `0cfb87a1` and `9f9f61e2` are ancestors of HEAD.
- All eight modified files exist and both tasks' automated verify commands passed.

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-12-02*
