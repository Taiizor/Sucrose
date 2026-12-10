---
phase: 05-m4-product-features
plan: 72
subsystem: i18n
tags: [localization, machine-translation, es, fr, hi, id, it, ja, review-marks]

requires:
  - phase: 05-m4-product-features
    provides: Round D English keys (05-55..05-70) in sucrose.en.yml and service.en.yml; 05-71 translations (AR, HE, CS, DA, DE, EL)
provides:
  - Machine translations of every Round D Rust-only Portal and service key in ES, FR, HI, ID, IT, JA
  - Review marks (machine translation, needs review) for those keys in both review lists
affects: [05-73, 05-74, 05-75]

actuals:
  tokens: 55000
  tasks: 2
  commits: 3
plan_head_before: 4a65904029c4debea7610719949a72e74969aad6
plan_head_after: 8bf3c9d86c0e2495314f4adf2fa2aa18824dccb4

tech-stack:
  added: []
  patterns: ["flat dotted YAML keys appended in English order; one translated line per missing key; review marks re-recorded per language"]

key-files:
  created: []
  modified:
    - apps/sucrose-portal/locales/sucrose.es.yml
    - apps/sucrose-portal/locales/sucrose.fr.yml
    - apps/sucrose-portal/locales/sucrose.hi.yml
    - apps/sucrose-portal/locales/sucrose.id.yml
    - apps/sucrose-portal/locales/sucrose.it.yml
    - apps/sucrose-portal/locales/sucrose.ja.yml
    - apps/sucrose/locales/service.es.yml
    - apps/sucrose/locales/service.fr.yml
    - apps/sucrose/locales/service.hi.yml
    - apps/sucrose/locales/service.id.yml
    - apps/sucrose/locales/service.it.yml
    - apps/sucrose/locales/service.ja.yml
    - apps/sucrose-portal/translation-review.yml
    - apps/sucrose/translation-review.yml

key-decisions:
  - "Time units: HI uses short Hindi units (घं./मि./से.), ID jam/mnt/dtk, JA 時間/分/秒; ES, FR and IT keep the international symbols h, min, s, listed under same-as-english (Portal.WallpaperCycling.Unit.Hours/Minutes/Seconds)"
  - "Where an English sentence embeds a runtime name (a monitor, a rule condition, a bin) the translation uses a colon or keeps the name outside an inflected phrase; the IT size sentence puts the noun in parentheses so no article contraction is needed"
  - "Option names quoted inside a sentence (Portal.WallpaperCycling.Monitors.Disabled) use each language's own quotation marks and the legacy label of that language"

requirements-completed: []

duration: 15 min
completed: 2026-12-10
status: complete
---

# Phase 5 Plan 72: Round D translations ES, FR, HI, ID, IT, JA Summary

**Machine translations (D-22) of the 114 Round D Portal keys and 2 service keys into Spanish, French, Hindi, Indonesian, Italian and Japanese, each marked for review.**

## Performance

- **Duration:** about 15 min
- **Completed:** 2026-12-10
- **Tasks:** 2 (plus one follow-up fix commit)
- **Files modified:** 14

## Accomplishments

- 114 Portal keys (the consent window, the installation ID row, the Data and Discord hints, the crash dialog and notices, the cycling dialog, the System page and the reworded System and WallpaperCycling keys) and 2 service keys (`Portal.TrayIcon.RendererNotice`, `Portal.TrayIcon.ServiceNotice`) per language, in English file order.
- The eleven reworded legacy keys carry a translation of their new English text; the plan's verify compared each with the language's legacy XAML line and found none kept.
- Terms follow each language's legacy rows: wallpaper, theme, library, store, cache, log, settings, backup, restore, reset, Display Preferences and the three display-mode labels quoted in `Monitors.Disabled`; the Recycle Bin / Trash name comes from `%{bin}` unchanged. Register follows the existing Rust-only texts (ES usted, FR vous, IT tu, ID Anda, JA polite, HI आप).
- Every `%{name}` placeholder is kept; "Sucrose" and "Discord" are kept in every key whose English text names them (checked by the verify).

## Task Commits

1. **Task 1: ES, FR, HI** - `47d7d531` (feat)
2. **Task 2: ID, IT, JA** - `f49f747a` (feat)
3. **Fix: JA default word** - `8bf3c9d8` (fix)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] JA used 既定値 where the Portal's i18n test requires デフォルト**
- **Found during:** `cargo xtask ci` after Task 2 (test `i18n::tests::japanese_names_a_screen_a_default_and_a_corrupt_theme_with_the_legacy_words`)
- **Issue:** `Portal.SystemSettingPage.Reset.Confirm.Body` in JA said 既定値; the legacy Japanese texts say デフォルト and the test rejects 既定 in every Rust-only key.
- **Fix:** reworded to デフォルト, JA review mark re-recorded.
- **Files modified:** apps/sucrose-portal/locales/sucrose.ja.yml, apps/sucrose-portal/translation-review.yml
- **Commit:** `8bf3c9d8`

**2. [Plan allowance] same-as-english entries for ES, FR, IT**
- `Portal.WallpaperCycling.Unit.Hours`, `.Minutes`, `.Seconds` are `h`, `min`, `s` in ES, FR and IT, the same symbols as English; the plan allows this with the key listed under `same-as-english:` in apps/sucrose-portal/translation-review.yml and its reason here: the symbols are the standard short unit forms of those languages.

**3. AWAITING_TRANSLATION not touched.** xtask/src/localize.rs was not edited: this plan adds no key, only translations.

**Total deviations:** 1 auto-fixed bug (JA word), 1 plan-allowed same-as-english set. **Impact:** none beyond the one extra commit.

## What was run and what was only read

Run: the plan's two verify commands (each exit 0; `reworded=11 bad=` for both), `cargo xtask localize --check` (no line for ES, FR, HI, ID, IT, JA; 116 "is missing" lines for each of the 12 later languages and nothing else), `cargo xtask localize --review-mark` for the six languages, `cargo xtask ci` (fmt and clippy passed; its test step stopped at the JA failure above), then `cargo test --workspace --no-fail-fast` after the fix: 3880 passed, 0 failed, 139 ignored, 87 binaries; `cargo fmt --all -- --check` clean. No Rust code changed, so clippy was not rerun after the fix. `git ls-files --eol` shows i/lf w/lf for the touched locale and review files. Only read, not judged by a native speaker: the translations themselves (review marks stay until the round's Turkish review and later reviews).

## Names later plans rely on

No renamed or moved symbol. No new public name and no new test. Review lists: ES, FR, IT same-as-english entries for the three `Portal.WallpaperCycling.Unit.*` keys.

## Known Stubs

None.

## Issues Encountered

None besides the JA word above.

## Next Phase Readiness

05-73 and 05-74 translate the remaining 12 languages (KO, MS, NB, NL, PL, PT, RO, RU, SV, TR, UK, ZH): `cargo xtask localize --check` reports 116 missing keys for each and nothing else.

## Self-Check: PASSED

- Commits 47d7d531, f49f747a, 8bf3c9d8 exist on develop-rust.
- All 14 modified files exist and are LF.
