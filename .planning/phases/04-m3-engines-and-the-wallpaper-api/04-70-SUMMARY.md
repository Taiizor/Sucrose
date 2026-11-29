---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 70
subsystem: portal-rule-state-and-sound
tags: [portal, settings, performance, sound, perf-01, play-02, play-03, play-04, gpui, round-d, localization]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "RuntimeState.rule and rule_condition (04-58), PortalSettings.sound and the four sound SettingChange variants (04-68), the Performance row title keys (04-69)"
provides:
  - "banner::rule_banner and rule_banner_text: the info banner of the Performance tab while a rule holds the wallpaper"
  - "DisabledReason::Paused and Closed carry the rule condition; the Use tooltip reads \"Use (Paused): Processor Usage\""
  - "The Sound group on General (Engine Volume with level speaker, 220 px slider and 48 px readout, the two sound-rule checkboxes, Sensitivity 1..10)"
  - "keys Portal.LibraryCard.PausedBy, Portal.LibraryCard.ClosedBy and Portal.PerformanceSettingPage.Banner"
affects: [04-71]
requirements-completed: []
commits: 3
plan_head_before: 1b814f3afff37f6cbf8417e55bd8d05c64c78df4
plan_head_after: 4ac5e1401fb3806b05b1ec431d26ad552027bc2b
actuals:
  tokens: 14250
  tasks: 3
  commits: 3
tech-stack:
  added: []
  patterns: ["a pure text function (rule_banner_text) tested apart from the element that shows it", "a slider that sends on release only: the Change event just repaints, Release sends when the value differs from the broadcast one", "GROUP_TITLES constant pins the group order of a settings page in one test"]
key-files:
  created: []
  modified:
    - apps/sucrose-portal/src/banner.rs
    - apps/sucrose-portal/src/app.rs
    - apps/sucrose-portal/src/library/card.rs
    - apps/sucrose-portal/src/settings/general.rs
    - apps/sucrose-portal/src/assets.rs
    - apps/sucrose-portal/src/i18n.rs
    - apps/sucrose-portal/locales/sucrose.en.yml
    - docs/FEATURES.md
key-decisions:
  - "The condition travels inside DisabledReason::Paused(Option<RuleCondition>) and Closed(...), so the tooltip and the suffix cannot name a different condition than the service reported"
  - "No banner when the service reports a rule but no condition: the Portal cannot name what it was not told, so it shows nothing rather than guess"
  - "PausedBy and ClosedBy are two keys with the same English text (%{use} (%{state}): %{condition}) so a language can order the words differently for each"
requirements:
  - PERF-01
  - PLAY-02
  - PLAY-03
  - PLAY-04
duration: 13 min
completed: 2026-11-29
status: complete
coverage:
  - id: D1
    description: "While a rule is active the Performance tab shows \"<Action>: <condition>. Playback continues when it recovers.\" between header and content"
    requirement: PERF-01
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/banner.rs#banner_names_the_action_and_the_condition_and_promises_recovery"
        status: pass
    human_judgment: false
  - id: D2
    description: "A card a rule disables reads Use (Paused) or Use (Closed) with the condition in its tooltip, the same condition the tray names"
    requirement: PERF-01
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/library/card.rs#a_card_a_rule_disables_names_the_condition_the_service_reports"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/library/card.rs#every_condition_reads_the_same_in_the_use_tooltip_as_in_the_tray"
        status: pass
    human_judgment: false
  - id: D3
    description: "General has a Sound group between Appearance & Behavior and Library with Engine Volume, the two sound-rule checkboxes and Sensitivity 1..10"
    requirement: PLAY-02
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/general.rs#sound_the_group_sits_between_appearance_and_library"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/general.rs#sound_dragging_the_slider_sends_nothing_and_releasing_it_sends_once"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/general.rs#sound_the_sensitivity_commits_clamped_to_one_through_ten"
        status: pass
    human_judgment: false
  - id: D4
    description: "The banner and the Sound group look as specified in the running Portal"
    verification:
      - kind: other
        ref: "target/state-banner.png and target/state-sound.png (PrintWindow captures)"
        status: pass
    human_judgment: true
    rationale: "Layout and visual fit are judged by eye; the Use suffix on a card was not captured (see Issues Encountered)"
---

# Phase 4 Plan 70: The rule banner, the Use suffix and the Sound group Summary

**The Performance tab names the active rule in an info banner, disabled library cards say "Use (Paused): <condition>", and General has a Sound group (Engine Volume slider that sends on release, two sound-rule checkboxes, Sensitivity 1..10) in its legacy place.**

## Performance

- **Duration:** 13 min
- **Started:** 2026-11-29T17:29:00Z
- **Completed:** 2026-11-29T17:42:30Z
- **Tasks:** 3
- **Files modified:** 8

## Accomplishments

- `banner::rule_banner_text` builds the sentence from `RuntimeState.rule` and `rule_condition` only (T-04-151): "Paused: Memory Usage. Playback continues when it recovers."; no active rule, or a rule without a named condition, gives no banner. `PortalApp` adds it under the connection banner on the Performance tab only.
- `DisabledReason::Paused` and `Closed` carry the condition; `Portal.LibraryCard.PausedBy` and `ClosedBy` give "Use (Paused): Processor Usage" and "Use (Closed): Session Lock". A test proves every one of the 15 conditions ends with the tray's `RuleCondition::title`, and that the banner names the same title.
- The Sound group sits between Appearance & Behavior and Library: a level speaker icon (VolumeX at 0, Volume 1-33, Volume1 34-66, Volume2 67-100), the 220 px slider and a 48 px readout. A drag only repaints; the release sends `WallpaperVolume` once and only when it differs from the broadcast value. `VolumeDesktop` and `VolumeSilent` are checkboxes; Sensitivity is a number field clamped to 1..10 and committed on Enter or blur. A refused change shows the broadcast value again, and a Portal that is not connected sends nothing.
- Captures with the real service and Portal on a scratch library (MemoryPerformance Pause at 1, every other rule Resume):
  - `target/state-banner.png` (916x608): the Performance tab shows the info banner "Paused: Memory Usage. Playback continues when it recovers." between the tab row and the "Performance" heading, one line, with the Info icon.
  - `target/state-sound.png` (916x1100, the window enlarged by a size-only call on the Portal's own window): Appearance & Behavior, then Sound with the Engine Volume row (speaker icon, slider at 100%, "100%" readout), the two unchecked checkboxes with their legacy labels and Sensitivity (Seconds) 5, then Library.
  - Service log: one `rule active condition=Memory action=Pause` line and `engine started engine="BuiltInGif"`.

## Task Commits

1. **Task 1: The rule shows on cards and on the Performance tab** - `ffe78535` (feat)
2. **Task 2: The Sound group on General** - `04bd31d5` (feat)
3. **Task 3: Captures and FEATURES** - `4ac5e140` (docs)

**Plan metadata:** the SUMMARY commit that follows this file.

## Files Created/Modified

- `apps/sucrose-portal/src/banner.rs` - `rule_banner_text`, `rule_banner` and their tests (CRLF kept)
- `apps/sucrose-portal/src/app.rs` - the banner on the Performance tab
- `apps/sucrose-portal/src/library/card.rs` - the condition inside the Paused and Closed reasons, the tooltip, tests
- `apps/sucrose-portal/src/settings/general.rs` - the Sound group, `volume_icon`, `GROUP_TITLES`, the page tests
- `apps/sucrose-portal/src/assets.rs` - Volume, Volume1, Volume2, VolumeX
- `apps/sucrose-portal/src/i18n.rs`, `apps/sucrose-portal/locales/sucrose.en.yml` - the three new keys and the required-key list
- `docs/FEATURES.md` - the volume, sound-rule, library card and Performance rows

## Decisions Made

See key-decisions in the front matter. The four sound texts and the Sound heading are the legacy keys already imported (`Portal.Area.Sound`, `Portal.GeneralSettingPage.EngineVolume.*`); only the three keys above are new.

## Deviations from Plan

### Auto-fixed Issues

None needed beyond the plan.

### Process notes

- The two tdd="true" tasks were written test and code together and committed once each: the tests were not run against the missing code first (a missing symbol is a compile error, not a valid RED), so no separate test commit exists.
- Task 3's "Sound group" capture needed a taller window: the Portal opens at 900x600 and the group lies below the fold, and no input may be synthesized to scroll. A throwaway PowerShell call (kept in the scratchpad, not in the repository) set only the size of the Portal's own window; no other window was touched.

**Total deviations:** 0 auto-fixed. **Impact:** none.

## Issues Encountered

- The first banner capture (160x28) picked a small helper window; a second run with a longer wait captured the 916x608 main window.
- The Use suffix on a real card was not captured: the plan asks for the banner and the Sound group captures only; the suffix is covered by unit tests.
- The Performance Counters note ("None of the performance rules below will work.") shows while the counters are on. It is the 04-69 page behavior (a fixed info alert in the row footer), not changed here; flagged for /gsd-verify-work.
- PERF-01, PLAY-02, PLAY-03 and PLAY-04 are left to 04-71 and Round E as the plan says; `requirements-completed` is empty.

## Authentication Gates

None.

## Known Stubs

None.

## Threat Flags

None. T-04-151 holds: the banner and the suffix read only the `RuleCondition` enum through fixed localized titles.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

- 04-71 (the final Round D checkpoint) can show a maintainer the banner while a real rule holds the wallpaper and can set the volume from the General tab.
- `cargo xtask ci` passes (fmt, clippy, workspace tests, exit 0). No process started by this plan is left running (checked with tasklist).

---
*Phase: 04-m3-engines-and-the-wallpaper-api*
*Completed: 2026-11-29*

## Self-Check: PASSED

- Files found: banner.rs, general.rs, the two captures.
- Commits found: ffe78535, 04bd31d5, 4ac5e140.
- Acceptance: `fn rule_banner` count 2 (the element and its text function), `VolumeSilent` count 5 in general.rs, banner.rs keeps CRLF.
