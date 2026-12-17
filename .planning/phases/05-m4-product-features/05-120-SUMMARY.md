---
phase: 05-m4-product-features
plan: 120
subsystem: i18n
tags: [localization, machine-translation, lock-screen, portal, desk-10]
requires:
  - phase: 05-m4-product-features
    provides: "05-117 keys and filter; 05-119 the first twelve languages"
provides:
  - "The 15 Round F Portal.ThemeLockScreen keys in Korean, Malay, Norwegian Bokmal, Dutch, Polish, Portuguese, Romanian, Russian, Swedish, Turkish, Ukrainian and Chinese (Simplified), each marked for review"
  - "The test-only AWAITING_TRANSLATION filter removed: the_committed_locale_files_have_no_problem runs plain"
affects: [05-122]
actuals:
  tokens: 28000
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns: ["machine translations appended in English order, marked with localize --target portal --review-mark"]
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
  - "Windows' own names for the lock and sign-in screens are used in each language; only the Turkish legacy file holds a human glossary (Kilit Ekranı, Uygula), the other legacy lock screen texts are the branch's English"
  - "Portuguese follows the Brazilian wording of the existing pt file (tela de bloqueio, você); Dutch uses je, Chinese writes no space around Latin names, as each existing file does"
  - "Turkish: only the 15 new keys carry review marks; --review-mark tr marks all 489 keys, so the other 474 lines were removed from the tr section to keep the texts the maintainer already approved in 05-99 approved"
requirements-completed: []
plan_head_before: b90d70730958156276e98f9454a9bdc98faf877f
plan_head_after: dc1616193a8ce24ca0194f4d9321b6aaa7282457
commits: 2
duration: 12min
completed: 2026-12-17
status: complete
---

# Phase 5 Plan 120: Round F Portal strings in the other 12 languages Summary

**The Lock Screen dialog's 15 Rust-only texts now read in Korean, Malay, Norwegian, Dutch, Polish, Portuguese, Romanian, Russian, Swedish, Turkish, Ukrainian and Chinese, each key marked "machine translation, needs review" (D-22), and the awaited-translation test filter is gone, so all 24 Rust-only languages pass the plain locale check.**

## Accomplishments

- 15 keys x 12 languages appended to `sucrose.<xx>.yml` in English order as double-quoted scalars; no bidirectional control character or carriage return; Sucrose, Windows, GIF and Win + L kept as names.
- `cargo xtask localize --target portal --review-mark <xx>` run for the 12 languages after the last text edit (Turkish re-marked after one fix, see Deviations). 180 new lines in `apps/sucrose-portal/translation-review.yml` (15 per language), plus the new `tr:` heading.
- Removed `AWAITING_TRANSLATION`, `is_awaiting_translation` and `an_awaited_translation_is_told_from_any_other_problem` from `xtask/src/localize.rs`; `the_committed_locale_files_have_no_problem` now uses `problems()` directly.
- No translation equals English, so the `same-as-english:` list did not change.

## Task Commits

1. **Task 1: KO, MS, NB, NL, PL, PT** - `538d0125` (feat)
2. **Task 2: RO, RU, SV, TR, UK, ZH and the filter removal** - `dc161619` (feat)

## Deviations from Plan

**1. [Rule 1 - Bug] Turkish "Sucrose'u" failed the Turkish inflection test**
- **Found during:** Task 2 verify (`cargo test -p sucrose-portal`)
- **Issue:** `i18n::tests::turkish_inflects_sucrose_as_the_legacy_turkish_texts_do` allows only the vowel-final suffixes of the legacy texts (yi, ye, nin, de, den, yle); the TurnOff text said "Sucrose'u".
- **Fix:** "Sucrose'yi", then `--review-mark tr` re-run. File: `apps/sucrose-portal/locales/sucrose.tr.yml`.
- **Committed in:** `dc161619`

**2. [Judgment] Turkish review list holds only the 15 new keys**
- **Found during:** Task 2. The Turkish section had been cleared after the maintainer's review (05-99), and `--review-mark tr` writes all 489 Rust-only keys, which would put approved texts back under review. The 474 other lines were deleted from the generated `tr:` section by hand; the 15 hashes are the tool's. `--review-check` and `--check` pass. The plan's verify (every Round F key marked) holds.

**Total deviations:** 1 auto-fixed (Rule 1), 1 judgment call. **Impact:** none on scope.

## Issues Encountered

None beyond the above.

## What was run and what was only read

Run: the plan's key and mark check (scratch script, 15 keys in 6 languages for each task), `cargo xtask localize --check` (exit 0, no problem line), `--review-check` (exit 0), `cargo test -p sucrose-portal` (941 passed, 0 failed), `cargo test -p xtask -- localize::` (`the_committed_locale_files_have_no_problem ... ok`, 36 passed), `cargo xtask ci` (exit 0, log `target/vlog/120-ci.log`). No FFI, COM, registry or process code changed, so no 20x loop. Only read: the translations were not checked by a native speaker; no window was opened and the dialog was not captured at the new text widths (longest buttons, Russian/Ukrainian/Polish, are for the review step). The Turkish text is for the maintainer's "Türkçe tamam" in 05-122.

## Names later plans rely on

None new. `AWAITING_TRANSLATION`, `is_awaiting_translation` and `an_awaited_translation_is_told_from_any_other_problem` no longer exist.

## Known Stubs

None.

## Threat Flags

None. T-05-333: no bidi control or CR (verify script), every key marked for review. T-05-SC: no manifest or `Cargo.lock` change.

## Self-Check: PASSED

- Commits `538d0125` and `dc161619` are in HEAD; the 12 locale files, the review list and `xtask/src/localize.rs` changed as listed; `git ls-files --eol` shows i/lf w/lf.
