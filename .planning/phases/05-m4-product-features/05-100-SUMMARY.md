---
phase: 05-m4-product-features
plan: 100
subsystem: tray-log
tags: [tray, logging, update, gap-closure, g-05-14, tray-02]
requires:
  - phase: 05-m4-product-features
    provides: "05-82 live percent label of the Check for Updates item; 05-99 S7 and the Round E UAT that found the INFO flood"
provides:
  - "tray_menu::progress_only: a pure decision that a relabel only moves the update item's percent"
  - "refresh_tray logs such a relabel at DEBUG; every other relabel and rebuild keeps its INFO line"
affects: [05-101, gsd-verify-work]
gap_ids: [G-05-14]
plan_head_before: d1cb70761af1fb6630d7ca96cac42d1f484267b2
plan_head_after: fbf135c3ccdbd3bb7be025f161d57ced5a0deedf
actuals:
  tokens: 9000
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A high-rate relabel is separated from the rare ones by a pure function next to tray_menu::changes, with the previous input remembered in TrayMemo"
key-files:
  created: []
  modified:
    - apps/sucrose/src/tray_menu.rs
    - apps/sucrose/src/service.rs
    - docs/FEATURES.md
key-decisions:
  - "No percent filter in update.rs (planner choice kept): every 250 ms report is already a new percent at the measured speeds, and the Update window needs every report"
requirements-completed: []
duration: 4 min
completed: 2026-12-15
status: complete
---

# Phase 5 Plan 100: Tray log during an update download Summary

**A download's percent steps of the tray's Check for Updates item are logged at DEBUG through the pure tray_menu::progress_only; stage changes and every other relabel or rebuild keep their INFO line unchanged (G-05-14).**

## Performance

- **Duration:** about 4 min
- **Started:** 2026-12-15T22:16:00Z
- **Completed:** 2026-12-15T22:21:00Z
- **Tasks:** 2
- **Files modified:** 3

## Accomplishments
- `tray_menu::progress_only(old, new, was, now)` is true only when changes() says Relabel, both update states are Progress with different values, and the entries are equal once the top-level Check for Updates item is left out.
- `TrayMemo.shown_update` remembers the update state of the shown menu; it is set in build_tray and in refresh_tray wherever `shown` is set.
- refresh_tray logs such a relabel with `tracing::debug!(locale, update, "tray menu updated")`. The INFO line (`locale`, `items`, "tray menu updated") and the rebuild line are byte-for-byte as before.
- docs/FEATURES.md TRAY-02 row: the "Known noise" sentence is replaced by the DEBUG rule.

## Task Commits

1. **Task 1: progress_only, TrayMemo.shown_update, refresh_tray log branch** - `400b6d52` (fix)
2. **Task 2: FEATURES TRAY-02 sentence** - `fbf135c3` (docs)

## Names later plans rely on
- `tray_menu::progress_only` (pub fn), `TrayMemo.shown_update` (private field in apps/sucrose/src/service.rs).
- New tests: `tray_menu::tests::a_percent_step_of_the_update_item_is_a_progress_only_relabel`, `stage_changes_and_unchanged_percents_are_not_progress_only`, `a_percent_step_together_with_another_change_is_not_progress_only`, plus the helper `built` in the tests module.
- No name was renamed or moved.

## Verification (what was run)
- Run: the four named tests with --exact (each `... ok`); the whole `tray_menu::tests::` module (42 passed, 0 failed); `cargo clippy -p sucrose --all-targets -- -D warnings` clean; `cargo fmt --all`; the acceptance greps (progress_only 1 in tray_menu.rs and 1 in service.rs; "tray menu updated" 2 non-comment occurrences in service.rs; FEATURES old sentence 0, G-05-14 1; FEATURES stays LF, no trailing newline kept).
- Only read, not run: tests/foundation.rs a_culture_change_relabels_the_tray_within_a_second (a desktop test that starts the service with a visible tray; not #[ignore], it skips itself unless the service runs, and I did not start it). Its INFO line is unchanged by this plan: a language change alters the other entries, so progress_only is false (unit-tested with Turkish). The workspace gate of the orchestrator covers the rest.
- Not run: no app, no real download; the DEBUG branch of refresh_tray itself is not covered by a log-capturing test, only the decision it calls.
- Loop of the test binary 20 times: not needed, this plan adds no COM, shell, registry, process or pipe call.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug in my own test] The "closing rule" case had no effect on a running wallpaper**
- **Found during:** Task 1
- **Issue:** A Closed rule only changes the menu while no wallpaper runs and a theme can start (build(): `startable_selected`), so my first test built it with a running wallpaper, got identical entries, and progress_only was true.
- **Fix:** The closing-rule case now compares a menu with startable_selected and no rule against the same with RuleState::Closed (asserted to be a Relabel first); progress_only is false.
- **Files modified:** apps/sucrose/src/tray_menu.rs
- **Committed in:** 400b6d52

**Total deviations:** 1 (test error, no product code change). **Impact:** none.

## Issues Encountered
None. Out-of-scope findings: none.

## User Setup Required
None.

## Next Phase Readiness
Ready for 05-101. The tray label code is unchanged; only the log level of the percent steps moved.

## Self-Check: PASSED
- apps/sucrose/src/tray_menu.rs, apps/sucrose/src/service.rs and docs/FEATURES.md exist and carry the changes; commits 400b6d52 and fbf135c3 are ancestors of HEAD.
