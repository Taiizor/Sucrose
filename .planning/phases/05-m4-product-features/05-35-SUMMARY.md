---
phase: 05-m4-product-features
plan: 35
subsystem: portal-ui-tooltips
tags: [tooltip, rtl, own-direction, gpui, library-card, gap-closure, g-05-3a, g-05-3b]
gap_closure: true
gap_ids: [G-05-3a, G-05-3b]
requires:
  - phase: 05-m4-product-features
    provides: "05-34 helpers: text_tip, text_tooltip, own_direction_tip, own_direction_tooltip, TOOLTIP_MAX_WIDTH"
provides:
  - "library::card::Strip (Store/Library) and title_strip with tooltips on both card kinds"
  - "Every text tooltip of the Portal built by a 05-34 helper; gpui-component's Tooltip named only in theme.rs"
affects: [05-36, 05-37, verify-work]
plan_head_before: 491cde07b8910b34f50c6f2c49b91dd6c3b8692d
plan_head_after: e1f1a185e3555ea2619edc31d27c43c14c228b5d
actuals:
  tokens: 16000
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "A card strip line gets its tooltip from its own element id (Strip::id), so the innermost tooltip of the frame is the line's, the card's reason elsewhere"
key-files:
  created: []
  modified:
    - apps/sucrose-portal/src/library/card.rs
    - apps/sucrose-portal/src/store/card.rs
    - apps/sucrose-portal/src/status_bar.rs
    - apps/sucrose-portal/src/settings/row.rs
    - apps/sucrose-portal/src/settings/general.rs
    - apps/sucrose-portal/src/settings/arguments.rs
    - apps/sucrose-portal/src/settings/other.rs
    - apps/sucrose-portal/src/header.rs
    - docs/FEATURES.md
key-decisions:
  - "The Library and Store tab tooltips (Tab::tooltip takes the same builder closure) go through text_tooltip like the other Portal texts"
requirements-completed: []
coverage:
  - id: D1
    description: "A library card's title and description lines show tooltips in the text's own direction, none for a missing description (G-05-3a, legacy LibraryCard.xaml.cs:87-101)"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/library/card.rs#library_card_title_and_description_have_tooltips_like_the_legacy_card"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/library/card.rs#library_card_a_disabled_card_shows_its_reason_off_the_title_lines"
        status: pass
    human_judgment: true
    rationale: "Tests read the tooltip text and alignment recorded by the helpers in a GPUI test window, not the painted tooltip on a disabled card (the innermost-tooltip rule is read in gpui-pre, not painted); the maintainer hovers an enabled card in 05-37"
  - id: D2
    description: "Every remaining text tooltip of the Portal is built by a helper and so wraps at 260 px (G-05-3b)"
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/status_bar.rs#the_quote_tooltip_is_a_text_tooltip"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/general.rs#settings_library_path_tooltip_is_in_its_own_direction"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/settings/row.rs#settings_select_value_has_its_whole_text_as_the_tooltip"
        status: pass
    human_judgment: false
duration: 10min
completed: 2026-12-08
status: complete
---

# Phase 5 Plan 35: Library card tooltips and every text tooltip through the helpers Summary

**The library card's title and description lines carry own-direction tooltips like the legacy card, and the 18 remaining hand-built text tooltips of the cards, status bar, settings and header now use the 260 px helpers of 05-34, so gpui-component's Tooltip is named only in theme.rs**

## Performance

- **Duration:** 10 min
- **Started:** 2026-12-08T16:39Z
- **Completed:** 2026-12-08T16:49Z
- **Tasks:** 2
- **Files modified:** 9

## Accomplishments

- Tracer: `title_strip` takes a `Strip` (`Store(i)` or `Library(i)`); both card kinds give the two lines `own_direction_tooltip` of the plain text, with ids `library-card-title`/`library-card-description` (and the store ids as before). A card without a description has no description line, so no tooltip for it. The disabled card's reason is `text_tooltip`; GPUI shows the innermost tooltip, so the strip lines win over the reason (read in gpui-pre `prepaint_tooltip`, not painted).
- Call sites moved: library card (VersionTip pill, Customize, '+N' badge list), store card (details missing, incompatible pill, install control), status bar (memory, quote), settings row (disabled option; select value keeps its test-only `select-tooltip` note and builds `text_tip(..).build`), Open DevTools reason, read-only argument rows, header (Library tab, Store tab, search box) use `text_tooltip`; the library path (`path_text`), an argument value and the user agent use `own_direction_tooltip`.
- docs/FEATURES.md Library "Card" row records the legacy parity (LibraryCard.xaml.cs:87-98, 100-101), the 260 px wrap and the disabled-card rule.

## Task Commits

1. **Task 1 (tracer): library card title and description tooltips** - `a18ce687` (feat)
2. **Task 2: every remaining text tooltip through the helpers** - `e1f1a185` (feat)

**Plan metadata:** the docs commit that adds this SUMMARY.

## What was run

- `cargo test -p sucrose-portal card` (83 passed, includes the two new card tests and 05-34's store strip test), then `cargo test -p sucrose-portal` (703 passed, 0 failed).
- `cargo xtask ci` (fmt, clippy -D warnings, workspace tests): exit 0, 3396 passed, 0 failed (3392 after 05-34 plus the 4 new tests).
- Acceptance greps: no file but theme.rs contains `Tooltip::` or `tooltip::Tooltip`; `select-tooltip` appears twice in settings/row.rs; the nine files are `i/lf w/lf`.
- Only read, not run: the Linux and macOS cfg arms (no new cfg code was added; the new tests are platform-neutral); the painted tooltip of a disabled card.

## Names later plans rely on

- New: `library::card::Strip` (`pub(crate)`, variants `Store(usize)`, `Library(usize)`); `title_strip(title, description, card: Strip)` (the third parameter changed from `Option<usize>`).
- Debug selector `status-quote` (status bar quote) and `library-path` / `background-path` (the id doubles as the debug selector in `path_text`).
- New tests: `library_card_title_and_description_have_tooltips_like_the_legacy_card`, `library_card_a_disabled_card_shows_its_reason_off_the_title_lines` (library::card::tests), `the_quote_tooltip_is_a_text_tooltip` (status_bar::tests), `settings_library_path_tooltip_is_in_its_own_direction` (settings::general::tests).
- For 05-36: the component `.tooltip(<string>)` calls left (14, matches the plan's count): editor/controls.rs 928 (file dropdown Open) and 938 (Delete); editor.rs 834 (Restore), 845 (Refresh), 856 (Delete); header.rs 248 (back), 349 (theme toggle), 359 (Premium), 373 (Display Preferences), 386 (More), 411 (Settings); settings/arguments.rs 552 (Remove); settings/general.rs 1305 (library folder Open); store/card.rs 372 (More). Plus `settings/row.rs` 426, the select value closure, which stays a closure calling `text_tip(..).build` because it notes `select-tooltip` first; the editor help `own_direction_tooltip` calls of 05-34 are helpers.

## Deviations from Plan

None - plan executed exactly as written. Differences in names from the plan text only: `own_direction_tooltip` takes `&str` (05-34), so the library path, argument value and user agent call sites pass `&full` / `&tip`. The path test lives in `settings::general::tests` as the plan's grep expects; it renders `path_text` in its own test window rather than the whole General page. A `debug_selector` was added to the status bar quote and to `path_text` for the tests.

**Total deviations:** 0.

## Issues Encountered

None. No flaky test was seen in the full runs.

## Known Stubs

None.

## Threat Flags

None. T-05-76 is mitigated as planned: the card tooltips carry `own_direction` of the same text the line draws (checked in the embedded form by the new tests).

## Next Phase Readiness

05-36 adds the source scan and the 14 component markers (list above); 05-37 marks UI-06 and has the maintainer hover an enabled library card in Arabic and Turkish.

## Self-Check: PASSED

- apps/sucrose-portal/src/library/card.rs, store/card.rs, status_bar.rs, settings/{row,general,arguments,other}.rs, header.rs, docs/FEATURES.md exist and are modified in a18ce687 and e1f1a185 (both ancestors of HEAD).
