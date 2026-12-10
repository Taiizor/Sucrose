---
phase: 05-m4-product-features
plan: 74
subsystem: i18n
tags: [localization, machine-translation, ro, ru, sv, tr, uk, zh, review-marks]

requires:
  - phase: 05-m4-product-features
    provides: Round D English keys (05-55..05-70) in sucrose.en.yml and service.en.yml; 05-71..05-73 translations
provides:
  - Machine translations of every Round D Rust-only Portal and service key in RO, RU, SV, TR, UK, ZH
  - Review marks (machine translation, needs review) for those keys in both review lists
  - The test-only AWAITING_TRANSLATION filter of the locale check removed: every language has every Round D key
affects: [05-75]

actuals:
  tokens: 75000
  tasks: 2
  commits: 3
plan_head_before: 74fbe0ccf6abd3c65549400480c199f8f9ba44fe
plan_head_after: 4d0b963f42d1f25c6738073f6b7b9f1827627001

tech-stack:
  added: []
  patterns: ["flat dotted YAML keys appended in English order; one translated line per missing key; review marks re-recorded per language"]

key-files:
  created: []
  modified:
    - apps/sucrose-portal/locales/sucrose.ro.yml
    - apps/sucrose-portal/locales/sucrose.ru.yml
    - apps/sucrose-portal/locales/sucrose.sv.yml
    - apps/sucrose-portal/locales/sucrose.tr.yml
    - apps/sucrose-portal/locales/sucrose.uk.yml
    - apps/sucrose-portal/locales/sucrose.zh.yml
    - apps/sucrose/locales/service.ro.yml
    - apps/sucrose/locales/service.ru.yml
    - apps/sucrose/locales/service.sv.yml
    - apps/sucrose/locales/service.tr.yml
    - apps/sucrose/locales/service.uk.yml
    - apps/sucrose/locales/service.zh.yml
    - apps/sucrose-portal/translation-review.yml
    - apps/sucrose/translation-review.yml
    - xtask/src/localize.rs

key-decisions:
  - "Swedish tells Restore (Återställ inställningar) from Reset (Nollställ inställningar) because the legacy Swedish reset row already uses Återställ"
  - "Units: RO keeps h, min, s and SV keeps min and s as in English (same-as-english entries); RU ч мин с, UK год хв с, TR sa dk sn, ZH 小时 分钟 秒"

requirements-completed: []

duration: 14min
completed: 2026-12-10
status: complete
---

# Phase 5 Plan 74: RO, RU, SV, TR, UK, ZH translations of the Round D keys Summary

**All 114 Portal and 2 service Round D keys now exist in RO, RU, SV, TR, UK and ZH (machine translations, review-marked), and the last translation plan removed the test-only awaited-translation filter so `cargo xtask localize --check` exits 0 for all 24 languages.**

## Performance

- **Duration:** 14 min
- **Tasks:** 2 (plus the orchestrator-instructed filter removal)
- **Files modified:** 15

## Accomplishments

- Task 1 translated the keys into RO, RU, SV, Task 2 into TR, UK, ZH: 114 keys in each sucrose.<xx>.yml and 2 (the tray notice lines) in each service.<xx>.yml, in English order, placeholders kept, "Sucrose" and "Discord" kept.
- The eleven reworded legacy keys (List.Reset and the ten SystemSettingPage keys) carry a translation of the new English text; the check against each language's legacy line found none kept.
- Turkish keeps the legacy inflection (Sucrose'nin, Sucrose'yi, Discord'da), quotes option labels with curly quotes before "seçeneğine/seçenekleri", and uses the legacy words Kütüphane, Mağaza, Günlük, Önbellek, Duvar Kağıdı, Ekran Tercihleri. Diacritics are written out (ç ğ ı İ ö ş ü).
- Every language reuses its legacy term for theme, wallpaper, library, store, cache, log, backup, restore, reset, settings and the Display Preferences row names (read from legacy.<xx>.yml).
- Review marks re-recorded with `cargo xtask localize --review-mark` for ro, ru, sv, tr, uk, zh (452 Portal keys and 36 service keys each); the Turkish marks stay until "Türkçe tamam" in 05-75.
- same-as-english entries: ro `Portal.WallpaperCycling.Unit.{Hours,Minutes,Seconds}` (h, min, s are the same in Romanian), sv `Portal.WallpaperCycling.Unit.{Minutes,Seconds}`.

## Task Commits

1. **Task 1: RO, RU, SV** - `cd10418a` (feat)
2. **Task 2: TR, UK, ZH** - `2254ca3c` (feat)
3. **Orchestrator instruction: empty the awaited-translation list** - `4d0b963f` (chore)

**Plan metadata:** the docs commit that carries this SUMMARY.

## Decisions Made

- Swedish: the legacy reset row is "Återställ Inställningar", so Reset is "Nollställ inställningar" and Restore stays "Återställ inställningar", to keep the two buttons apart.
- Russian and Ukrainian name the Recycle Bin in guillemets (`«%{bin}»`) as the existing CorruptMoved texts do; Swedish uses `%{bin}` bare as its CorruptMoved text does.

## Deviations from Plan

### Orchestrator-instructed changes

**1. [Instruction] Removed AWAITING_TRANSLATION from xtask/src/localize.rs**
- **Why:** this is the last translation plan; the orchestrator note told the executor to remove `AWAITING_TRANSLATION`, `is_awaiting_translation` and `an_awaited_translation_is_told_from_any_other_problem` and restore the plain `the_committed_locale_files_have_no_problem` (as 3dc14995 did for Round C). The file is not in the plan's files_modified.
- **Commit:** 4d0b963f (separate chore commit after the translations).

Otherwise none: the plan was executed as written.

## Verification

Run (all from the repository root):
- `cargo xtask localize --check` before: 116 missing lines per language (RO, RU, SV, TR, UK, ZH) and nothing else; after: exit 0, no report at all.
- `cargo test -p sucrose-portal i18n` 38 passed; `cargo test -p sucrose -- every_language_resolves_every_key_the_service_uses` ok; `cargo test -p xtask localize` 32 passed.
- `cargo xtask ci` exit 0 (fmt, clippy -D warnings, tests): 3879 passed, 0 failed (3880 before, minus the removed filter test).
- A scratch script (the checks of the plan's verify, re-written in JavaScript, not the plan's python one-liner) compared against f2762482: no older key changed, every Round D key present, "Sucrose" and "Discord" present where the English names them, no reworded key equal to the legacy line, no bidirectional control character or carriage return; empty result for all six languages.

Only read, not run: the plan's own Python verify command (replaced by the scratch script above); the translations themselves are machine translations that nobody has reviewed (D-22); the 20x test-binary loop (no COM, shell or pipe code in this plan).

## Issues Encountered

None.

## Known Stubs

None.

## Next Phase Readiness

- 05-75 (the Round D checkpoint, with the Turkish review step TR) can run: all 24 languages carry every Round D key. After "Türkçe tamam" clear the Turkish marks with `cargo xtask localize --review-clear tr`.
- Machine translations of the six languages are unreviewed except by the Turkish step of 05-75.

## Names later plans rely on

None renamed or added. Removed (test-only): `AWAITING_TRANSLATION`, `is_awaiting_translation`, `an_awaited_translation_is_told_from_any_other_problem` in xtask/src/localize.rs; `the_committed_locale_files_have_no_problem` keeps its name.

## Self-Check: PASSED

Commits cd10418a, 2254ca3c and 4d0b963f are in HEAD; the 14 locale and review files and xtask/src/localize.rs exist and are LF.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-10*
