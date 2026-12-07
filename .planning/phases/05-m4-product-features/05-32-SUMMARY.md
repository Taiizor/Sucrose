---
phase: 05-m4-product-features
plan: 32
subsystem: i18n
tags: [localization, machine-translation, store, report]

requires:
  - phase: 05-m4-product-features
    provides: "05-31 translations of the same 29 keys into twelve languages; 05-23 and 05-29 Round B English keys; 05-01 localize --review-mark and --check"
provides:
  - "the 29 Round B Rust-only keys in KO, MS, NB, NL, PL, PT, RO, RU, SV, TR, UK, ZH, each marked for review"
  - "localize --check and the committed-files test fail again on any missing Round B key (the awaited-translation filter is gone)"
affects: [05-33]

actuals:
  tokens: 28000
  tasks: 2
  commits: 3
commits: 3
plan_head_before: cfc37101262ce6a3e153fa29bfc6aab397ba8d7a
plan_head_after: 2e807a242f0ff2840ce74129287de35522bc37d0

tech-stack:
  added: []
  patterns: ["a machine translation of a Rust-only key is appended in English file order and marked with localize --review-mark <xx>"]

key-files:
  created: []
  modified:
    - apps/sucrose-portal/locales/sucrose.ko.yml
    - apps/sucrose-portal/locales/sucrose.ms.yml
    - apps/sucrose-portal/locales/sucrose.nb.yml
    - apps/sucrose-portal/locales/sucrose.nl.yml
    - apps/sucrose-portal/locales/sucrose.pl.yml
    - apps/sucrose-portal/locales/sucrose.pt.yml
    - apps/sucrose-portal/locales/sucrose.ro.yml
    - apps/sucrose-portal/locales/sucrose.ru.yml
    - apps/sucrose-portal/locales/sucrose.sv.yml
    - apps/sucrose-portal/locales/sucrose.tr.yml
    - apps/sucrose-portal/locales/sucrose.uk.yml
    - apps/sucrose-portal/locales/sucrose.zh.yml
    - apps/sucrose-portal/translation-review.yml
    - xtask/src/localize.rs

key-decisions:
  - "Each language keeps the store word of its legacy Portal.Area.Store (Korean 상점, Malay Kedai, Norwegian butikk, Dutch winkel, Polish sklep, Portuguese loja, Romanian magazin, Russian магазин, Swedish butik, Turkish mağaza, Ukrainian магазин, Chinese 商店), so the tab and the page text name the store alike"
  - "Report terms follow the legacy Portal.StoreCard.MenuReport and ThemeReport.Reporter of each language (Portuguese reportar/relatório, Russian сообщить/сообщение, Ukrainian повідомити/звіт, Turkish raporla/rapor, Chinese 报告); Korean uses 신고 for the menu and button (legacy MenuReport) rather than 보고 of the legacy dialog heading"
  - "Address form follows the Rust-only file of each language written so far (Dutch and Swedish informal, Romanian, Russian, Ukrainian and Turkish formal, Polish imperative with Twoja, Portuguese and Norwegian neutral); Turkish keeps the legacy 'mail adresi'"

patterns-established:
  - "Placeholders were compared with English by script for all twelve languages before writing: no mismatch"

requirements-completed: []

coverage:
  - id: D1
    description: "The 29 Round B Rust-only keys exist in the twelve language files with the English placeholders kept, and every one is marked for review"
    requirement: UI-06
    verification:
      - kind: integration
        ref: "cargo -q xtask localize --check (the plan's Task 1 filter command exit 0, then cargo xtask localize --check exit 0 in Task 2)"
        status: pass
      - kind: unit
        ref: "cargo test -p sucrose-portal i18n; cargo xtask ci"
        status: pass
    human_judgment: true
    rationale: "Machine translations; reading them is the maintainer's review (D-22) and the look of the strings is 05-33's"

duration: 6min
completed: 2026-12-08
status: complete
---

# Phase 5 Plan 32: Round B store translations, second twelve languages Summary

**Machine translations of the 29 Round B store, broken/unknown page and report-dialog keys into KO, MS, NB, NL, PL, PT, RO, RU, SV, TR, UK and ZH, marked for review, so all 24 non-English languages now hold every Round B key and the locale check no longer filters them.**

## Performance

- **Duration:** about 6 min
- **Tasks:** 2 (plus one Rule 3 deviation commit)
- **Files modified:** 14

## Accomplishments
- 29 keys per language (348 texts) appended in the English file order: Portal.BrokenStorePage.DescriptionText, Portal.UnknownStorePage.DescriptionText, 15 Portal.StorePage.* (including MenuReport) and 12 Portal.ThemeReport.*.
- Every text is marked in apps/sucrose-portal/translation-review.yml with its hash (localize --review-mark per language).
- No text equals English, so no same-as-english entry was added for any language.
- Keys translated per language: 29 each; no term was chosen against the legacy glossary except Korean menu/button 신고 (see Decisions).

## Task Commits

1. **Task 1: KO, MS, NB** - `d24e3724` (feat)
2. **Task 2: NL, PL, PT, RO, RU, SV, TR, UK, ZH** - `2729bd88` (feat)
3. **Deviation (Rule 3): empty the awaited-translation list** - `2e807a24` (chore)

**Plan metadata:** the docs(05-32) commit that follows this file.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Emptied AWAITING_TRANSLATION in xtask/src/localize.rs**
- **Found during:** after Task 2 (orchestrator note 11: 05-23's test constant says 05-31 and 05-32 empty it)
- **Issue:** the committed-files test filtered the missing Round B keys, so a missing translation would not fail cargo xtask ci
- **Fix:** removed the constant, `is_awaiting_translation` and the test of the filter (the constant would have been dead code with an empty list); `the_committed_locale_files_have_no_problem` now asserts that `problems()` is empty
- **Files modified:** xtask/src/localize.rs (not in the plan's files_modified)
- **Verification:** cargo xtask ci exit 0
- **Committed in:** 2e807a24

**Total deviations:** 1 auto-fixed (1 blocking). **Impact on plan:** none on the translations; the test is stricter.

## Issues Encountered
None.

## What was run and what was only read
- Run: `cargo xtask localize --review-mark <xx>` for the twelve languages; the plan's two automated verify commands (Task 1 strict filter exit 0 with 261 expected missing-key lines for the nine languages of Task 2; Task 2 `cargo xtask localize --check` exit 0 plus the i18n test and per-language greps); `git ls-files --eol` shows i/lf w/lf for all touched locale files and translation-review.yml; `cargo fmt --all` and `cargo xtask ci` (fmt, clippy -D warnings, tests) exit 0 after the xtask change: 3366 passed, 0 failed (3367 before, minus the removed filter test).
- Only read: the translations are machine translations written by the executor, not reviewed by a native speaker (D-22); no window was drawn, so how the strings look is 05-33's check. Cross-platform clippy for Linux and macOS was not run (no Rust code beyond a removed test and filter).

## Names later plans rely on

Removed: `AWAITING_TRANSLATION` and `is_awaiting_translation` (test-only items in xtask/src/localize.rs) and the test `an_awaited_translation_is_told_from_any_other_problem`. Nothing new was added. After this plan every Rust-only language file must hold every key of sucrose.en.yml, and `cargo xtask ci` fails when one is missing.

## Complete rule

This plan marks no requirement: `requirements-completed: []` (UI-06 is marked by 05-33 after the A2 isolate capture and the Arabic and Hebrew eye checks).

## Next Phase Readiness
05-33 (maintainer checkpoint) can run: every Round B store string exists in all 25 languages.

## Self-Check: PASSED
- Commits d24e3724, 2729bd88 and 2e807a24 exist on develop-rust; the 13 locale and review files and xtask/src/localize.rs exist and are LF.
