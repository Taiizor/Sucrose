---
phase: 05-m4-product-features
plan: 52
subsystem: i18n
tags: [localization, machine-translation, review-marks, rtl]
requires:
  - phase: 05-m4-product-features
    provides: "05-38..05-51 hold every Round C English key in sucrose.en.yml"
provides:
  - "The 93 Rust-only Round C Portal keys in AR, HE, CS, DA, DE, EL, ES, FR, HI, ID, IT and JA"
  - "Review marks (text hashes) for those 1116 texts in apps/sucrose-portal/translation-review.yml"
affects: [05-53, 05-54]
actuals:
  tokens: 30000
  tasks: 2
  commits: 2
plan_head_before: 85910ecf73e8619b6e46c970bdd4edd806b4f9c0
plan_head_after: 2ce6e4b4c8e250b9da80cca7f9578499377cb7f0
tech-stack:
  added: []
  patterns: ["Round C machine translations appended in English key order, one review mark per text"]
key-files:
  created: []
  modified:
    - apps/sucrose-portal/locales/sucrose.ar.yml
    - apps/sucrose-portal/locales/sucrose.he.yml
    - apps/sucrose-portal/locales/sucrose.cs.yml
    - apps/sucrose-portal/locales/sucrose.da.yml
    - apps/sucrose-portal/locales/sucrose.de.yml
    - apps/sucrose-portal/locales/sucrose.el.yml
    - apps/sucrose-portal/locales/sucrose.es.yml
    - apps/sucrose-portal/locales/sucrose.fr.yml
    - apps/sucrose-portal/locales/sucrose.hi.yml
    - apps/sucrose-portal/locales/sucrose.id.yml
    - apps/sucrose-portal/locales/sucrose.it.yml
    - apps/sucrose-portal/locales/sucrose.ja.yml
    - apps/sucrose-portal/translation-review.yml
key-decisions:
  - "Theme, wallpaper, library, store and folder words follow each language's Round B Rust-only texts, with the legacy theme-dialog titles as the glossary for the menu and button texts"
  - "Portal.Enum.CompatibilityType.Access is the language's legacy line of 524e44e4 (only the English apostrophe changed); UnforeseenConsequences is a translation of the new English sentence"
requirements-completed: []
duration: 13 min
completed: 2026-12-09
status: complete
---

# Phase 5 Plan 52: Round C machine translations (AR, HE, CS, DA, DE, EL, ES, FR, HI, ID, IT, JA) Summary

**The 93 Round C Rust-only Portal keys (theme dialogs, card menu, import, share, drop, CompatibilityType) are machine translated into twelve languages with every %{name} placeholder kept and every text marked "needs review" by hash (D-22).**

## Performance

- **Duration:** 13 min
- **Started:** 2026-12-09T11:14:00Z
- **Completed:** 2026-12-09T11:27:00Z
- **Tasks:** 2
- **Files modified:** 13 (12 language files, the review list)

## Accomplishments

- AR, HE, CS (task 1, commit bc1b5218) and DA, DE, EL, ES, FR, HI, ID, IT, JA (task 2, commit 2ce6e4b4): 93 keys each, 1116 texts. The key list is every key of sucrose.en.yml that the Round C base commit 524e44e4 does not have, in English order.
- `cargo xtask localize --review-mark <xx>` was run for each language: each language got 93 new hashes in the Portal review list (only additions; no existing mark, hash or same-as-english entry changed). `apps/sucrose/translation-review.yml` was rewritten by the same command with no diff.
- `Portal.Enum.CompatibilityType.Access` equals the language's legacy line at 524e44e4 in all twelve files; `UnforeseenConsequences` is a fresh translation and differs from the legacy line.
- No bidirectional control character (U+200E, U+200F, U+202A..U+202E, U+2066..U+2069) and no CR in any of the twelve files; AR and HE are plain text in their own script. `git ls-files --eol` shows `i/lf w/lf` for all twelve files and the review list.
- No text needed a same-as-english allowance: every text differs from English, so nothing was added under `same-as-english:`.

## Task Commits

1. **Task 1: AR, HE, CS** - `bc1b5218` (feat)
2. **Task 2: DA, DE, EL, ES, FR, HI, ID, IT, JA** - `2ce6e4b4` (feat)

**Plan metadata:** the docs commit that follows this SUMMARY.

## Glossary choices (keys translated per language: 93)

- **Theme word:** AR "السمة" (no vowel marks, as the Round B Arabic texts), HE "נושא" (as Round B; the legacy "ערכת נושא" is not used because Round B writes "נושאים"), CS "téma", DA "tema", DE "Theme" (Round B; the legacy dialogs say "Thema"), EL "θέμα", ES "tema", FR "thème", HI "थीम", ID "tema", IT "tema", JA "テーマ".
- **Wallpaper:** AR "خلفية" (the legacy Create Wallpaper line is quoted as «إنشاء خلفية شاشة»), HE "טפט", CS "tapeta", DA "tapet", DE "Hintergrundbild" (0fcd8329), EL "ταπετσαρία", ES "fondo de pantalla", FR "fond d'écran", HI "वॉलपेपर", ID "wallpaper", IT "sfondo", JA "壁紙".
- **Bin:** every sentence takes the language's own bin through `%{bin}` with the preposition Round B used (DE "in den", ES/FR "a la / vers la", IT "nel", CS "do složky", EL «%{bin}» in quotes to avoid inflecting the name, JA "に").
- **Types:** "Web" stays "Web" in HE (1192de0e); AR uses "ويب"; Video and Application are written as plain words inside the drop sentences, the Type.* engine labels are untouched.
- **Japanese:** デフォルト (7da0f7f3). The first draft used 既定; the Portal i18n test `japanese_names_a_screen_a_default_and_a_corrupt_theme_with_the_legacy_words` caught it and the two texts were corrected in the task 2 commit.
- **Words where the legacy line was avoided:** DA "Gennemgå tema" instead of the legacy "Anmeld Tema" (which reads as "report"); HE "מחבר" for author (legacy file has a vowelled form) and "עטיפה" for cover; FR "téléversement" for upload (legacy says "téléchargement"). Hebrew legacy words carry vowel marks; none were copied.
- **Reason clauses** of `Portal.ThemeCreate.Guard.Reason.*` are written per language to fit "because %{reason}" (AR "لأنه", HE "מפני ש", CS/ES/FR/IT/DA "weil/porque/car/perché/fordi" forms, JA "…ため").

## Decisions Made

None beyond the glossary above; D-22 is the maintainer's decision.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Japanese "既定" against the legacy "デフォルト"**
- **Found during:** Task 2 verify (the first `cargo test -p sucrose-portal i18n` run failed)
- **Issue:** `ja Portal.ThemeCreate.PreviewNote.Default` and `CoverNote` used 既定 where the Portal's Japanese texts use デフォルト.
- **Fix:** both texts rewritten with デフォルト, review marks of ja refreshed, verify re-run in full.
- **Files modified:** apps/sucrose-portal/locales/sucrose.ja.yml, apps/sucrose-portal/translation-review.yml
- **Committed in:** 2ce6e4b4 (the fix happened before the task commit)

---

**Total deviations:** 1 auto-fixed (1 bug). **Impact:** none on scope.

## Issues Encountered

None. The first task 2 verify run stopped at the i18n test above; the rerun passed.

## What was run and what was only read

Run: both tasks' automated verify blocks, exactly as written in the plan (exit 0 each): the localize gate (`cargo -q xtask localize --check` reports only Round C keys missing in the twelve languages 05-53 translates, 1116 problem lines in the summary count and none for AR, HE, CS, DA, DE, EL, ES, FR, HI, ID, IT, JA), `cargo test -p sucrose-portal i18n` (38 passed, 0 failed), the legacy Access / Unforeseen comparison, the CR and bidi scans, and `cargo xtask ci` (fmt, clippy -D warnings, tests: exit 0). Only read: the Hebrew and Arabic translations were not displayed in the app and no screenshot was taken; no app or test binary was started, so nothing needed stopping. The translations are machine drafts by the executor, checked for placeholders and glossary only; the Turkish review of the round does not cover these languages, and they stay marked for review.

## Out-of-scope findings

None. `AWAITING_TRANSLATION` in xtask/src/localize.rs is left as it is (12 languages still lack the keys; 05-53 removes it).

## Names later plans rely on

No name was renamed, moved or added. 05-53 translates the same 93 keys (the keys of `sucrose.en.yml` absent from the base commit 524e44e4) into KO, MS, NB, NL, PL, PT, RO, RU, SV, TR, UK, ZH and then removes `AWAITING_TRANSLATION`; `cargo xtask localize --check` still lists the missing ones for those twelve languages.

## Known Stubs

None.

## Threat Flags

None. T-05-109 mitigated: `--check` found no placeholder mismatch; the texts hold no markup; every text is marked for review.

## Next Phase Readiness

05-53 (the remaining twelve languages) and 05-54 (the Round C run) can proceed.

## Self-Check: PASSED

- Commits bc1b5218 and 2ce6e4b4 are ancestors of HEAD.
- All twelve language files hold `Portal.ThemeCreate.Create` and `Portal.LibraryDrop.Title`.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-09*
