---
phase: 05-m4-product-features
plan: 96
subsystem: i18n
tags: [localization, machine-translation, ko, ms, nb, nl, pl, pt, setup, portal]
requires:
  - phase: 05-m4-product-features
    provides: "05-81 Update window keys, 05-83 Update group keys, 05-88..05-90 setup.en.yml and its review list, 05-94 and 05-95 same-as-english sections of the review lists"
provides:
  - "sucrose.<xx>.yml of KO, MS, NB, NL, PL, PT with the 22 Round E Portal keys"
  - "setup.<xx>.yml of KO, MS, NB, NL, PL, PT with all 76 setup keys"
  - "the review marks of those six languages in both review lists"
affects: [05-97, 05-98, 05-99]
status: complete
plan_head_before: 31f7a59134c7cc2db7328b168b955f875d5d2fd9
plan_head_after: 122a1277ff098966ad9ce41cf9f8193bf9af5cbb
commits: 2
actuals:
  tokens: 60000
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "setup texts that repeat a Portal consent-window text copy the language's Portal text verbatim (Portal.Consent.* and the two Hint keys from sucrose.<xx>.yml; switch labels, their descriptions and the Privacy Policy title from the legacy file)"
key-files:
  created:
    - apps/sucrose-setup/locales/setup.ko.yml
    - apps/sucrose-setup/locales/setup.ms.yml
    - apps/sucrose-setup/locales/setup.nb.yml
    - apps/sucrose-setup/locales/setup.nl.yml
    - apps/sucrose-setup/locales/setup.pl.yml
    - apps/sucrose-setup/locales/setup.pt.yml
  modified:
    - apps/sucrose-portal/locales/sucrose.ko.yml
    - apps/sucrose-portal/locales/sucrose.ms.yml
    - apps/sucrose-portal/locales/sucrose.nb.yml
    - apps/sucrose-portal/locales/sucrose.nl.yml
    - apps/sucrose-portal/locales/sucrose.pl.yml
    - apps/sucrose-portal/locales/sucrose.pt.yml
    - apps/sucrose-portal/translation-review.yml
    - apps/sucrose-setup/translation-review.yml
key-decisions:
  - "Portal.OtherAbout.CheckForUpdates reuses each language's legacy Portal.StoreCard.MenuUpdate text (the English is identical)"
  - "Portal.OtherSettingPage.Update.Compressed (.7z) and .Executable (.exe) stay as written and are listed under same-as-english for all six languages; Norwegian Setup.Done.Start (Start Sucrose) equals English and is listed in the setup list"
  - "Terms follow each language's existing Portal texts: classic Sucrose app (KO 기존, MS klasik, NB klassisk, NL klassieke, PL klasyczna, PT clássico), the Windows sign-in setting as the Priority-startup texts name it, wallpaper as each legacy file names it (KO 벽지, MS wallpaper, NB bakgrunnsbilde, NL wallpaper, PL tapeta, PT papel de parede), Portuguese Excluir as the legacy Delete Theme row"
  - "The installer is named by each language's own word: KO 설치 프로그램, MS Pemasang, NB installasjon, NL installatie, PL instalator, PT instalador; the quoted option labels of Setup.Uninstall.ChoiceDelete and ChoiceKeep are the exact KeepSettings and DeleteSettings labels of the language"
requirements-completed: []
coverage:
  - id: D1
    description: "KO, MS, NB, NL, PL, PT hold every Round E Portal key and every setup key, with English placeholders kept"
    verification:
      - kind: other
        ref: "target/vlog/96-check.py run as 'python3 -I target/vlog/96-check.py 96-ab ko,ms,nb,nl,pl,pt ro,ru,sv,tr,uk,zh': key sets, review marks, consent pairs, bidi and CR checks"
        status: pass
    human_judgment: true
    rationale: "Machine translations; wording quality is the human review of D-22"
duration: 14 min
completed: 2026-12-15
---

# Phase 5 Plan 96: Round E translations KO, MS, NB, NL, PL, PT Summary

**Machine translations of the 22 Round E Portal keys and the 76 setup keys into Korean, Malay, Norwegian Bokmal, Dutch, Polish and Portuguese, marked for review, with the setup's consent texts identical to the Portal's.**

## Performance

- **Duration:** 14 min
- **Started:** 2026-12-15T12:09:00Z
- **Completed:** 2026-12-15T12:23:00Z
- **Tasks:** 2
- **Files modified:** 14 (6 new setup files, 6 Portal locale files, 2 review lists)

## Accomplishments

- Each sucrose.<xx>.yml now holds exactly the keys of sucrose.en.yml (22 Round E keys appended in English order); no other key was changed (reworded keys: 0, only a comment line of the English file changed).
- Each setup.<xx>.yml holds exactly the 76 keys of setup.en.yml. 11 keys per language copy a Portal text (Portal.Consent.Title, Body, SearchText, Note, the two switch labels with their descriptions and hints, and the Privacy Policy title); the verify compared 36 consent pairs (6 per language) and found no difference.
- Both review lists mark exactly the keys of each language, re-recorded with --target portal and --target setup after the last text edit.
- The verify summary line: round_e=22 reworded=0 setup=76 consent_pairs=36 current=75 exit=1. cargo xtask localize --check names no file of the six languages; its remaining problems are the "is missing" lines of RO, RU, SV, TR, UK, ZH (each lacking exactly the 22 Round E keys), so it exits 1 for that reason alone.

## Task Commits

1. **Task 1: KO, MS, NB** - 3fc04a80 (feat)
2. **Task 2: NL, PL, PT** - 122a1277 (feat)

**Plan metadata:** the docs(05-96) commit that holds this SUMMARY, STATE.md and ROADMAP.md.

## Names later plans rely on

No name was renamed. New files: setup.ko/ms/nb/nl/pl/pt.yml. The setup review list's same-as-english section now has an nb entry (Setup.Done.Start); the Portal list's section has Update.Compressed and Update.Executable for KO, MS, NB, NL, PL, PT. The verify script of this plan is target/vlog/96-check.py (not committed), the same script as the plans' inline python.

## What was run and what was only read

Run: the plan's verify python (extracted to target/vlog/96-check.py and run as a plain command with all six languages as the "this" set, result target/vlog/96-ab-files.txt: only the summary line), cargo xtask localize --check (target/vlog/96-ab.log), cargo test -p sucrose-portal i18n (38 passed), rtl_ (45 passed), theme::tests (40 passed, including component_tooltip_labels_fit_in_260_px_in_every_language), every_language_resolves_the_required_keys for the Portal and the setup, cargo test -p sucrose-setup i18n (6 passed) and rtl_ (2 passed, rtl_setup_pages_mirror and rtl_uninstall_dialog_mirrors), and cargo xtask ci (exit 0; 4193 passed, 0 failed counted from the log). git diff against HEAD showed no change in apps/sucrose, xtask or a legacy file before the commits. No app was started and no real data, network or OS entry was touched. Only read: the glossary of the legacy files. The translations are machine translations that nobody who speaks the languages has reviewed.

## Deviations from Plan

### Process

**1. Review-list split by hand.** The review lists hold the marks of all six languages, so to keep Task 1 and Task 2 as separate commits the Task 1 commit was staged with the nl, pl and pt marks and same-as-english entries removed (the working copy kept the full content), and Task 2 added the rest. The verify ran once over all six languages before the commits; the content of the two commits together equals the verified tree.

**2. Verify run from a file.** The inline python of the verify was written to target/vlog/96-check.py and run as a plain command (the orchestrator's command-form note).

No translation or code deviation: none of the plan's rules needed an exception.

## Issues Encountered

- The first verify run flagged Norwegian Setup.Done.Start ("Start Sucrose" is the correct Norwegian imperative and equals English); it was listed under same-as-english in the setup review list and the check passed.

## Known Stubs

None.

## Threat Flags

None.

## Next Phase Readiness

05-97 translates RO, RU, SV, TR, UK, ZH (Turkish marks stay until 05-99). After this plan --check lists 6 x 22 = 132 missing keys, all of Round E.

## Self-Check: PASSED

The 12 locale files exist, commits 3fc04a80 and 122a1277 are ancestors of HEAD, the review lists mark exactly the keys of the six languages.
