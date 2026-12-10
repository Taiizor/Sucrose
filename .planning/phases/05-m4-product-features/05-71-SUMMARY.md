---
phase: 05-m4-product-features
plan: 71
subsystem: i18n
tags: [localization, machine-translation, ar, he, cs, da, de, el, review-marks]

requires:
  - phase: 05-m4-product-features
    provides: Round D English keys (05-55..05-70) in sucrose.en.yml and service.en.yml
provides:
  - Machine translations of every Round D Rust-only Portal and service key in AR, HE, CS, DA, DE, EL
  - Review marks (machine translation, needs review) for those keys in both review lists
affects: [05-72, 05-73, 05-74, 05-75]

actuals:
  tokens: 60000
  tasks: 2
  commits: 2
plan_head_before: 4f58823e3385372dac7631f2febb17c05ecfd459
plan_head_after: e7ea1f94041df843464ec19fa519b0b8f95b3bdb

tech-stack:
  added: []
  patterns: ["flat dotted YAML keys in English order; one translated line per missing key; review marks re-recorded per language"]

key-files:
  created: []
  modified:
    - apps/sucrose-portal/locales/sucrose.ar.yml
    - apps/sucrose-portal/locales/sucrose.he.yml
    - apps/sucrose-portal/locales/sucrose.cs.yml
    - apps/sucrose-portal/locales/sucrose.da.yml
    - apps/sucrose-portal/locales/sucrose.de.yml
    - apps/sucrose-portal/locales/sucrose.el.yml
    - apps/sucrose/locales/service.ar.yml
    - apps/sucrose/locales/service.he.yml
    - apps/sucrose/locales/service.cs.yml
    - apps/sucrose/locales/service.da.yml
    - apps/sucrose/locales/service.de.yml
    - apps/sucrose/locales/service.el.yml
    - apps/sucrose-portal/translation-review.yml
    - apps/sucrose/translation-review.yml

key-decisions:
  - "Time units are short but differ from English so no same-as-english entry is needed (CS hod./min./sek., DA t/min./sek., DE Std/Min/Sek, EL ώ/λ/δ, AR س/د/ث, HE שע'/דק'/שנ')"
  - "Where an English sentence embeds a runtime name (a monitor, a rule condition, a bin) the translation uses a parenthesis, colon or quotes instead of a case-sensitive preposition, so no language needs inflection of the inserted name"

requirements-completed: []

duration: 11 min
completed: 2026-12-10
status: complete
---

# Phase 5 Plan 71: Round D translations AR, HE, CS, DA, DE, EL Summary

**Machine translations (D-22) of the 114 Round D Portal keys and 2 service keys into Arabic, Hebrew, Czech, Danish, German and Greek, each marked for review.**

## Performance

- **Duration:** 11 min
- **Tasks:** 2
- **Files modified:** 14

## Accomplishments

- Every Round D key (consent window, installation ID row, Data and Discord hints, crash dialog and notices, cycling dialog, System page, reworded System and WallpaperCycling keys) now has a translation in the six languages; `cargo xtask localize --check` prints no line for them. Its only remaining reports are the same 116 keys missing in the 18 languages of 05-72..05-74.
- The eleven reworded legacy keys carry a translation of the new English text; the plan's verify compared each with the language's legacy XAML line and found none kept.
- Older keys are unchanged (the diff is additions only: 114 lines per Portal file, 2 per service file).
- Glossary taken from each language's legacy file: DE Hintergrundbild / Theme / Shop / Protokolldateien / Papierkorb; DA tapet / tema / butik / logfiler / Papirkurv; CS tapeta / téma / obchod / záznam / Koš; EL ταπετσαρία / θέμα / κατάστημα / αρχεία καταγραφής / Κάδος; AR خلفية / سمة / متجر / سجلّ; HE טפט / נושא / חנות / יומן (masculine imperative and masculine "Sucrose" verbs as the existing HE file does).
- "Sucrose" and "Discord" are kept in every key whose English text names them (checked by the verify). Placeholders were compared with the English text by my own script before writing, and `--check` passes. Arabic and Hebrew carry no bidirectional control characters (the verify scans for them; I stripped a stray U+200F I had typed in AR).

## Task Commits

1. **Task 1: AR, HE, CS** - `2577b78e` (feat)
2. **Task 2: DA, DE, EL** - `e7ea1f94` (feat)

## Files Created/Modified

The six `sucrose.<xx>.yml` and six `service.<xx>.yml` files named above and the two `translation-review.yml` lists (each language re-marked with `cargo xtask localize --review-mark <xx>`: 452 Portal keys and 36 service keys per language).

## Decisions Made

See key-decisions. No entry in docs/DECISIONS.md is needed (D-22 stands). No same-as-english entry was added.

## Deviations from Plan

None - plan executed exactly as written. No `AWAITING_TRANSLATION` change was needed: this plan only translates, and the list belongs to the languages not yet done.

**Total deviations:** 0.

## What was run and what was only read

Run: both tasks' automated verify commands from the plan (exit 0 each; the three Portal i18n tests and the service i18n test passed; the reworded/old-key script printed `reworded=11 bad=` for both groups; the bidi scan printed `bad=`), `cargo xtask localize --check` before (114 Portal and 2 service keys missing per language) and after (nothing for the six languages), and `cargo xtask ci` (exit 0, fmt, clippy and tests). Not run: no app was started, no screenshot taken, no RTL layout run (no Rust or UI file changed). The quality of the translations is machine work read by nobody yet; the Turkish review of 05-75 and later reviews read the marked keys back (D-22).

## Issues Encountered

None. CS and DA first had units equal to English ("min", "s"); they were changed to dotted/Czech or Danish forms instead of adding allowances.

## Names later plans rely on

None renamed or added (no symbol changed).

## Known Stubs

None.

## Threat Flags

None.

## Next Phase Readiness

05-72 (next translation group) can use the same method: the 116 Round D keys are listed by `cargo xtask localize --check` for each remaining language.

## Self-Check: PASSED

- Commits `2577b78e` and `e7ea1f94` are in HEAD; the 14 files exist and `--check` reports nothing for ar, he, cs, da, de, el.
