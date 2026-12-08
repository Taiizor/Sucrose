---
phase: 05-m4-product-features
plan: 37
subsystem: ui
tags: [tooltips, rtl, arabic, gpui, uat, gap-closure]
requires:
  - phase: 05-m4-product-features
    provides: "05-34 tooltip helpers (260 px wrap, own direction), 05-35 library card tooltips, 05-36 tooltip guard scan and component label rule"
provides:
  - "The maintainer's tooltip check of the UAT gaps G-05-3a and G-05-3b on a release build (T1, T2, T3 passed)"
  - "UI-06 marked complete (Complete rule, case 1)"
affects: [gsd-verify-work, docs/FEATURES.md, docs/GPUI.md]
gap_closure: true
gap_ids: [G-05-3a, G-05-3b]
requirements-completed: [UI-06]
actuals:
  tokens: 9000
  tasks: 3
  commits: 1
plan_head_before: 2a8bd0e9
plan_head_after: e4349afb
key-files:
  created: []
  modified: [docs/FEATURES.md, docs/GPUI.md]
key-decisions:
  - "UI-06 is Complete by case 1: U1, U2, T1, T2 and T3 all passed"
duration: 17min
completed: 2026-12-08
status: complete
coverage:
  - id: D1
    description: "Tooltips carry the drawn text and wrap at 260 px; machine proofs (cargo xtask ci, the eight named tooltip and editor tests on the Windows text system)"
    requirement: UI-06
    verification:
      - kind: integration
        ref: "target/gap-05/ci.log, tooltip.log, rtl.log (cargo xtask ci 3399 passed, 0 failed; eight named tests ok)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Arabic store description tooltip wraps at about 260 px, lines flush right, period at the left end (T1)"
    requirement: UI-06
    verification: []
    human_judgment: true
    rationale: "A tooltip shows only on a real hover; the maintainer looked at it on the release build and answered Tamam"
  - id: D3
    description: "Arabic library card title and description tooltips exist, the description's period at the left end (T2)"
    requirement: UI-06
    verification: []
    human_judgment: true
    rationale: "Real hover on the release build; the maintainer answered Tamam"
  - id: D4
    description: "A long left-to-right store description tooltip wraps with lines flush left (T3)"
    requirement: UI-06
    verification: []
    human_judgment: true
    rationale: "Real hover on the release build in Turkish; the maintainer answered Tamam"
---

# Phase 5 Plan 37: Tooltip check and UI-06 mark Summary

**The maintainer hovered the Arabic store and library tooltips and a Turkish store tooltip on a release build of 05-34..05-36 and all three looked as described, so G-05-3a and G-05-3b are seen closed and UI-06 is Complete.**

## Performance

- **Duration:** 17 min of agent time (the maintainer's run took 5 min: T0 17:20:47Z to the answers at 17:25:40Z)
- **Started:** 2026-12-08T17:13Z
- **Completed:** 2026-12-08T17:30Z
- **Tasks:** 3 (Task 1 unattended, Task 2 ready gate, Task 3 the run and close-out)
- **Files modified:** 2 (docs/FEATURES.md, docs/GPUI.md)

## Accomplishments

- Task 1 proved the gap closure unattended on HEAD 2a8bd0e9 (ancestry of the 05-34..05-36 SUMMARYs, clean tracked tree under apps/crates/xtask, `cargo xtask ci`, the eight named tests, the release build) and readied target/uat-05.
- The maintainer's run: three cells (T1, T2, T3) in two steps, all passed.
- Docs: "Tooltip check of 05-37" added to docs/GPUI.md; the Tooltips row of docs/FEATURES.md is done; the "25 languages, RTL ..." row is done (UI-06 complete).

## Task 1 proofs (unattended, HEAD 2a8bd0e9)

| Step | What ran | Outcome |
|---|---|---|
| U1 | `cargo xtask ci` (target/gap-05/ci.log) | exit 0; 3399 passed, 0 failed, 136 ignored |
| U2 | `cargo test -p sucrose-portal tooltip` (tooltip.log) and `cargo test -p sucrose-portal rtl_the_windows_text_system` (rtl.log) | exit 0; ok lines for all eight tests: tooltip_text_wraps_at_260_px_on_the_windows_text_system, tooltip_breaks_a_word_longer_than_the_line_on_the_windows_text_system, rtl_a_theme_text_tooltip_draws_its_period_at_the_left_on_the_windows_text_system, tooltip_alignment_follows_the_ui_for_portal_texts_and_the_text_for_theme_texts, no_text_tooltip_outside_theme_text_tip, component_tooltip_labels_fit_in_260_px_in_every_language, rtl_the_windows_text_system_reads_the_display_row_tooltip_from_the_right, rtl_the_windows_text_system_draws_an_editor_label_with_its_period_at_the_left |
| U3 | `cargo build --release -p sucrose -p sucrose-portal` (build.log) | exit 0; both executables exist |

Scratch data (target/uat-05): TelemetryData false, AppVisible true, LibraryPreview and StorePreview true, the two Hide settings false, Culture left at TR; the two store themes and the library's Kintsugi have AR title and AR description ending in a period; the old Log folder was moved to target/gap-05/uat-05-log-before-20261208T171843Z. Not run by me: Linux and macOS builds (CI covers them).

## Maintainer run (verbatim replies with translations)

- Ready gate (Task 2): "Başla" (translation: "Start"), with the C# app closed from its tray first.
- T0: 2026-12-08T17:20:47Z (20:20:47 local), the first Portal log line; the Portal was started with focus by the orchestrator with SUCROSE_DATA_DIR=target/uat-05, WSLENV=SUCROSE_DATA_DIR, SUCROSE_LOG=info.
- Step 1 (Arabic): language applied code="ar" at 17:23:53Z. T1 reply "Tamam" ("Fine"); T2 reply "Tamam" ("Fine").
- Step 2 (Turkish): language applied code="tr" source=settings at 17:25:10Z. T3 reply "Tamam" ("Fine").
- The three answers were given together at 17:25:40Z. No step was skipped, no comment beyond "Tamam". Presentation deviation only: the dialog said the Portal would be closed after the third answer, so that answer took the place of "bitti".
- Stop: 17:25:48Z `taskkill.exe /IM sucrose-portal.exe` and `/IM sucrose.exe`, `/F` after 10 s for the two sucrose.exe that answered "can only be terminated forcefully"; tasklist.exe at 17:26:03Z showed 0 Rust Sucrose processes. Only Rust executables were named. The full record is in target/gap-05/replies.txt.

## Log findings (target/gap-05/logs, copies newer than run-start.stamp)

- L1: no `panicked` and no ` ERROR ` line in the four logs (Portal, Service, Renderer, CefRenderer).
- L2: `language applied code="ar"` (17:23:53Z) and `code="tr"` (17:25:10Z, source=settings) present.
- L3: no `post sent` line (TelemetryData off).

## UI-06 parts x proof

| UI-06 part | Outcome |
|---|---|
| 25 languages, live switch, tray, caret, zh-TW/zh-HK | cited: 05-18-SUMMARY.md, 05-33 U1 |
| Right-to-left glyph order | cited: 05-21's captures |
| A2, the period and the order of embedded right-to-left text, wrapped lines in order | cited: efe584f9, 06d482e6 (D-059), the maintainer's look of 2026-12-08 |
| Store page mirrors in Arabic and Hebrew, six more languages | cited: 05-UAT tests 3 and 4 |
| Tooltips carry the drawn text and wrap at 260 px (machine) | U1, U2: PASS |
| Arabic store description tooltip | T1: PASS ("Tamam") |
| Arabic library card title and description tooltips | T2: PASS ("Tamam") |
| A long left-to-right tooltip wraps, flush left | T3: PASS ("Tamam") |
| Hebrew Display Preferences row tooltip reads from the right | U2 (rtl_the_windows_text_system_reads_the_display_row_tooltip_from_the_right): PASS, not in the run |
| A word longer than the line is broken | U2 (tooltip_breaks_a_word_longer_than_the_line_on_the_windows_text_system): PASS |
| Theme text tooltip follows its own direction | U2 (tooltip_alignment_follows_the_ui_for_portal_texts_and_the_text_for_theme_texts, store_card_tooltips_carry_the_drawn_text_aligned_by_its_own_direction, both in `cargo xtask ci`): PASS; T1 and T3 show the same-direction cases |
| The editor draws its labels in their own direction | U2 (rtl_the_windows_text_system_draws_an_editor_label_with_its_period_at_the_left, editor_draws_labels_in_their_own_direction): PASS; no eye check, no scratch theme has Arabic property texts |

## Marks by the Complete rule

Rule (shared three cases): "(1) the run finished and every proof of the requirement's last part passed -> the SUMMARY lists it in `requirements-completed`; (2) the run finished but a proof of the requirement measured a FAIL or a step of it was not checked -> the SUMMARY's front matter says `status: complete` (the run finished), the requirement is left out of `requirements-completed`, and the failure or the unchecked step is recorded verbatim and flagged for /gsd-verify-work; (3) the run was skipped or did not finish -> a halted SUMMARY (`status: halted`) with `requirements-completed: []`". This plan's addition: the required cells are U1, U2, T1, T2 and T3.

Case 1 applies: the run finished and U1, U2, T1, T2, T3 all passed, so `requirements-completed: [UI-06]`. G-05-3a and G-05-3b are seen closed on the screen they were reported on; 05-UAT.md is not edited here (the reconcile step of /gsd-verify-work marks them from the gap_ids).

## Task Commits

1. **Task 1: Unattended proofs, release build, scratch data** - no commit (the plan writes only under target/)
2. **Task 2: Ready gate** - no commit (reply "Başla")
3. **Task 3: The run, close-out, docs** - `e4349afb` (docs: tooltip check recorded, Tooltips and UI-06 rows)

**Plan metadata:** the SUMMARY commit that follows (docs: complete plan).

## Files Created/Modified

- `docs/GPUI.md` - "Tooltip check of 05-37" sentence in the tooltip helper bullet
- `docs/FEATURES.md` - Tooltips row to done with the check; "25 languages, RTL ..." row: UI-06 complete (gap closure 05-34..05-37), the "stays" sentence replaced, status done. The file keeps its missing final newline.
- Scratch, not committed: target/gap-05 (ci.log, tooltip.log, rtl.log, build.log, prep.txt, steps.txt, run-start.stamp, replies.txt, logs/, uat-05-log-before-20261208T171843Z/)

## Decisions Made

None - followed the plan as specified.

## Deviations from Plan

- **05-36 carry-over: 13 component tooltips, not 14.** The Ukrainian Restore Default label measured 263 px, so the editor's Restore button moved to a `text_tooltip` wrapper (id `property-restore-tip`); wherever the plan text says 14 marker lines or keys, the tree has 13. Recorded, not "fixed".
- **Presentation only:** the maintainer's three answers came in one dialog after both steps, so the third answer took the place of "bitti". All three cells were answered after both steps were done.

**Total deviations:** 0 auto-fixed (the items above are carry-overs and a presentation note). **Impact:** none on the proofs.

## Open observations for /gsd-verify-work (not required cells)

- On GPUI's Windows text system the Display Preferences row tooltip in Arabic and Hebrew keeps "resolution, title" as one left-to-right chunk with the monitor name at the right end (the row's own line has the same order); recorded in docs/FEATURES.md and 05-34. The maintainer did not look at it in this run; `rtl_the_windows_text_system_reads_the_display_row_tooltip_from_the_right` passes.
- Not looked at by the maintainer, cut to keep the run short: the Hebrew Display Preferences row tooltip and an English theme text's tooltip left-aligned in the Arabic Portal; they rest on the named Windows-text-system tests (backstop).
- The editor's own-direction labels have no eye check: no scratch theme has Arabic property texts.

## What was run and what was only read

- Run: `cargo xtask ci`, the two tooltip test runs, the release build, the scratch-data checks (python over the scratch JSON only), the L1..L3 greps, the Task 3 automated verify (exit 0, GPUI.md count 1).
- Run by the orchestrator with the maintainer: the Portal on the real desktop (T1..T3); I never started an app or touched input.
- Only read: the 05-34..05-36 SUMMARYs. Not run: Linux and macOS builds; the workspace gate after this commit belongs to the orchestrator.

## Issues Encountered

None.

## Known Stubs

None.

## Threat Flags

None. T-05-79 mitigated: TelemetryData false throughout, L3 found no `post sent` line. T-05-78: every run used target/uat-05; only Rust executables were named to taskkill.

## Names later plans rely on

None new. This plan adds no code.

## Next Phase Readiness

The gap-closure round (05-34..05-37) is complete; /gsd-verify-work can re-verify G-05-3a, G-05-3b and G-05-4 and reconcile 05-UAT.md.

## Self-Check: PASSED

- target/gap-05/replies.txt, logs/ and prep.txt exist; docs/FEATURES.md and docs/GPUI.md carry the edits (e4349afb, an ancestor of HEAD); `git ls-files --eol` shows i/lf w/lf for both.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-08*
