---
phase: 05-m4-product-features
plan: 97
subsystem: i18n
tags: [localization, machine-translation, ro, ru, sv, tr, uk, zh, setup, portal]
requires:
  - phase: 05-m4-product-features
    provides: "05-81 Update window keys, 05-83 Update group keys, 05-88..05-90 setup.en.yml and its review list, 05-94..05-96 translations and same-as-english sections"
provides:
  - "sucrose.<xx>.yml of RO, RU, SV, TR, UK, ZH with the 22 Round E Portal keys"
  - "setup.<xx>.yml of RO, RU, SV, TR, UK, ZH with all 76 setup keys"
  - "the review marks of those six languages in both review lists; cargo xtask localize --check exits 0 for all 24 languages"
affects: [05-98, 05-99]
status: complete
plan_head_before: d04750b646830dd21fee57529f71bf5457336a73
plan_head_after: 30bf3c167793d84005b9aa9c24f0cbf8870404f8
commits: 2
actuals:
  tokens: 70000
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "setup texts that repeat a Portal consent-window text copy the language's Portal text verbatim (Portal.Consent.* and the two Hint keys from sucrose.<xx>.yml; switch labels, their descriptions and the Privacy Policy title from the legacy file)"
key-files:
  created:
    - apps/sucrose-setup/locales/setup.ro.yml
    - apps/sucrose-setup/locales/setup.ru.yml
    - apps/sucrose-setup/locales/setup.sv.yml
    - apps/sucrose-setup/locales/setup.tr.yml
    - apps/sucrose-setup/locales/setup.uk.yml
    - apps/sucrose-setup/locales/setup.zh.yml
  modified:
    - apps/sucrose-portal/locales/sucrose.ro.yml
    - apps/sucrose-portal/locales/sucrose.ru.yml
    - apps/sucrose-portal/locales/sucrose.sv.yml
    - apps/sucrose-portal/locales/sucrose.tr.yml
    - apps/sucrose-portal/locales/sucrose.uk.yml
    - apps/sucrose-portal/locales/sucrose.zh.yml
    - apps/sucrose-portal/translation-review.yml
    - apps/sucrose-setup/translation-review.yml
key-decisions:
  - "Portal.OtherAbout.CheckForUpdates reuses each language's legacy Portal.StoreCard.MenuUpdate text (the English is identical)"
  - "Portal.OtherSettingPage.Update.Compressed (.7z) and .Executable (.exe) stay as written and are listed under same-as-english for all six languages; Swedish Setup.Error.Detail (Version %{version}, %{architecture}. %{reason}) equals English and is listed in the setup list"
  - "Terms follow each language's existing Portal texts: installer RO programul de instalare, RU установщик, SV installationsprogrammet, TR yükleyici, UK установник, ZH 安装程序; wallpaper as each legacy file names it (RO tapet, RU обои, SV bakgrund, TR duvar kağıdı, UK шпалери, ZH 壁纸); Turkish inflects Sucrose as the legacy texts (Sucrose'yi, Sucrose'nin) and quotes the option labels before seçeneği with curly quotes; Romanian quotes with low-high quotes and asks politely; Swedish and Chinese keep the Round D spacing and tone (ZH no space around Latin names)"
  - "The quoted option labels of Setup.Uninstall.ChoiceDelete and ChoiceKeep are the exact KeepSettings and DeleteSettings labels of the language"
requirements-completed: []
coverage:
  - id: D1
    description: "RO, RU, SV, TR, UK, ZH hold every Round E Portal key and every setup key, with English placeholders kept"
    verification:
      - kind: other
        ref: "target/vlog/97-check.py (the plan's verify python) run as 'python3 -I target/vlog/97-check.py 97-b tr,uk,zh none': key sets, review marks, consent pairs, bidi and CR checks; summary line 'round_e=22 reworded=0 setup=76 consent_pairs=18 current=75 exit=0'"
        status: pass
    human_judgment: true
    rationale: "Machine translations; wording quality is the human review of D-22 (Turkish in 05-99)"
duration: 11 min
completed: 2026-12-15
---

# Phase 5 Plan 97: Round E translations RO, RU, SV, TR, UK, ZH Summary

**Machine translations of the 22 Round E Portal keys and the 76 setup keys into Romanian, Russian, Swedish, Turkish, Ukrainian and Chinese, marked for review, with the setup's consent texts identical to the Portal's; `cargo xtask localize --check` now exits 0 for all 24 languages.**

## Performance

- **Duration:** 11 min
- **Started:** 2026-12-15T12:30:20Z
- **Completed:** 2026-12-15T12:41:00Z
- **Tasks:** 2
- **Files modified:** 14 (6 new setup files, 6 Portal locale files, 2 review lists)

## Accomplishments

- RO, RU, SV (task 1) and TR, UK, ZH (task 2) have the 18 `Portal.Update.*` keys, `Portal.OtherAbout.CheckForUpdates`, `Portal.OtherSettingPage.Update.PerSecond` (with `%{unit}`), `.Compressed` and `.Executable` appended in English order, and a complete `setup.<xx>.yml` of 76 keys.
- 11 setup consent keys per language (Title, Body, the two switch labels with their descriptions and hints, SearchText, Note, PolicyTitle) are copied from the language's Portal texts; the plan's verify found 18 equal-English pairs (3 per language) and every one holds the language's Portal text, and I copied all 11 keys of the consent page the same way.
- Review marks re-recorded after the last edit with `--target portal` and `--target setup` per language (never without `--target`); Turkish marks set again for all 474 Portal keys and 76 setup keys, to be cleared only after "Türkçe tamam" in 05-99.
- No key outside Round E changed: the reworded count is 0 (only a header comment of sucrose.en.yml changed since the base commit).

## Task Commits

1. **Task 1: RO, RU, SV** - `149fccab` (feat)
2. **Task 2: TR, UK, ZH** - `30bf3c16` (feat)

**Plan metadata:** the docs commit after this SUMMARY.

## Names later plans rely on

No name was renamed or moved. New files: `apps/sucrose-setup/locales/setup.{ro,ru,sv,tr,uk,zh}.yml`. The same-as-english sections now also hold `Portal.OtherSettingPage.Update.Compressed` and `.Executable` for RO, RU, SV, TR, UK, ZH and `Setup.Error.Detail` for SV. 05-98 removes the test-only `AWAITING_TRANSLATION` filter (xtask/src/localize.rs untouched here).

## Decisions Made

No decision id was taken (no docs/DECISIONS.md entry; D-063..D-066 belong to other plans).

## Deviations from Plan

None - plan executed exactly as written. (The verify's python step was written to target/vlog/97-check.py and run with `python3 -I` per the orchestrator's command-form note; its text is the plan's.)

## What was run and what was only read

Run: `cargo xtask localize --check` (exit 1 after task 1 with only Round E lines of TR/UK/ZH, exit 0 after task 2, all "is current", 75 generated files), the plan's verify python for both tasks (summary line above, no failed check), `cargo test -p sucrose-portal i18n` (38 passed), `cargo test -p sucrose-setup i18n` (6 passed), `every_language_resolves_the_required_keys` of both crates, `rtl_update_dialog_mirrors`, `rtl_other_update_group_mirrors`, `rtl_uninstall_dialog_mirrors`, `rtl_setup_pages_mirror`, `theme::tests::component_tooltip_labels_fit_in_260_px_in_every_language`, `cargo fmt --all` and `cargo xtask ci` (exit 0, 4193 passed, 0 failed across its test output). `git diff --quiet HEAD` on apps/sucrose, xtask and the legacy locale files was clean before each commit. All touched files are `i/lf w/lf`. Only read: the translations' wording (machine translated, not reviewed by a native speaker); no app was started and no network or machine state was touched.

## Issues Encountered

None.

## Known Stubs

None.

## Next Phase Readiness

All 24 languages hold every Round E key; 05-98 can remove the `AWAITING_TRANSLATION` filter; 05-99 holds the Turkish review.

## Self-Check: PASSED

- apps/sucrose-setup/locales/setup.{ro,ru,sv,tr,uk,zh}.yml exist; commits 149fccab and 30bf3c16 are ancestors of HEAD.
