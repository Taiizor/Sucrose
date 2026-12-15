---
phase: 05-m4-product-features
plan: 95
subsystem: i18n
tags: [localization, machine-translation, es, fr, hi, id, it, ja, setup, portal]
requires:
  - phase: 05-m4-product-features
    provides: "05-81 Update window keys, 05-83 Update group keys, 05-88..05-90 setup.en.yml and its review list, 05-94 same-as-english section of the setup review list"
provides:
  - "sucrose.<xx>.yml of ES, FR, HI, ID, IT, JA with the 22 Round E Portal keys"
  - "setup.<xx>.yml of ES, FR, HI, ID, IT, JA with all 76 setup keys"
  - "the review marks of those six languages in both review lists"
affects: [05-96, 05-97, 05-98, 05-99]
status: complete
plan_head_before: edd738db4fa0970085601b1b9bbd11875d7e5c28
plan_head_after: a627acb2
commits: 1
actuals:
  tokens: 33000
  tasks: 2
  commits: 1
tech-stack:
  added: []
  patterns:
    - "setup texts that repeat a Portal consent-window text copy the language's Portal text verbatim (Portal.Consent.* and the two Hint keys from sucrose.<xx>.yml; switch labels, their descriptions and the Privacy Policy title from the legacy file); Setup.Error.TryAgain and Setup.Uninstall.Close copy the Portal's Try Again and Close"
key-files:
  created:
    - apps/sucrose-setup/locales/setup.es.yml
    - apps/sucrose-setup/locales/setup.fr.yml
    - apps/sucrose-setup/locales/setup.hi.yml
    - apps/sucrose-setup/locales/setup.id.yml
    - apps/sucrose-setup/locales/setup.it.yml
    - apps/sucrose-setup/locales/setup.ja.yml
  modified:
    - apps/sucrose-portal/locales/sucrose.es.yml
    - apps/sucrose-portal/locales/sucrose.fr.yml
    - apps/sucrose-portal/locales/sucrose.hi.yml
    - apps/sucrose-portal/locales/sucrose.id.yml
    - apps/sucrose-portal/locales/sucrose.it.yml
    - apps/sucrose-portal/locales/sucrose.ja.yml
    - apps/sucrose-portal/translation-review.yml
    - apps/sucrose-setup/translation-review.yml
key-decisions:
  - "Portal.OtherAbout.CheckForUpdates reuses each language's legacy Portal.StoreCard.MenuUpdate text (the English is identical)"
  - "Portal.OtherSettingPage.Update.Compressed (.7z) and .Executable (.exe) stay as written and are listed under same-as-english for all six languages; French Setup.Error.Detail equals English and is listed in the setup list"
  - "The installer is named by each language's own word: ES el instalador, FR l'installation (the Portal's programme d'installation for the Update window), HI सेटअप, ID Penyiapan (Update window: penginstal, as the Portal's engine-install text), IT l'installazione, JA セットアップ; the Windows sign-in setting is named as the legacy texts name it"
requirements-completed: []
coverage:
  - id: D1
    description: "ES, FR, HI, ID, IT, JA hold every Round E Portal key and every setup key, with English placeholders kept"
    verification:
      - kind: other
        ref: "target/vlog/95-check.py run as 'python3 -I target/vlog/95-check.py 95-c es,fr,hi,id,it,ja ko,ms,nb,nl,pl,pt,ro,ru,sv,tr,uk,zh': key sets, review marks, consent pairs, bidi and CR checks"
        status: pass
    human_judgment: true
    rationale: "Machine translations; wording quality is the human review of D-22"
duration: 34 min
completed: 2026-12-15
---

# Phase 5 Plan 95: Round E translations ES, FR, HI, ID, IT, JA Summary

**Machine translations of the 22 Round E Portal keys and the 76 setup keys into Spanish, French, Hindi, Indonesian, Italian and Japanese, marked for review, with the setup's consent texts identical to the Portal's.**

## Performance

- **Duration:** 34 min (includes a stalled permission prompt of about 20 minutes)
- **Started:** 2026-12-15T11:27:00Z
- **Completed:** 2026-12-15T12:01:00Z
- **Tasks:** 2
- **Files modified:** 14 (6 new setup files, 6 Portal locale files, 2 review lists)

## Accomplishments

- Each sucrose.<xx>.yml now holds exactly the 474 keys of sucrose.en.yml (22 Round E keys appended in English order); no other key was changed (reworded keys: 0, only a comment line of the English file changed).
- Each setup.<xx>.yml holds exactly the 76 keys of setup.en.yml. 13 keys per language copy a Portal text (11 consent keys, Try Again, Close); the verify compared 36 consent pairs (6 per language) and found no difference.
- Both review lists mark exactly the keys of each language (474 Portal, 76 setup), re-recorded with --target portal and --target setup after the last text edit.
- The verify summary line: round_e=22 reworded=0 setup=76 consent_pairs=36 current=75 exit=1. cargo xtask localize --check names no file of the six languages; its remaining problems are the "is missing" lines of the 12 languages (KO, MS, NB, NL, PL, PT, RO, RU, SV, TR, UK, ZH) that 05-96 and 05-97 translate, each lacking exactly the 22 Round E keys, so it exits 1 for that reason alone.

## Task Commits

1. **Task 1 (ES, FR, HI) and Task 2 (ID, IT, JA)** - a627acb2 (feat), one commit

**Plan metadata:** the docs(05-95) commit that holds this SUMMARY, STATE.md and ROADMAP.md.

## Names later plans rely on

No name was renamed. New files: setup.es/fr/hi/id/it/ja.yml. The setup review list's same-as-english section now has an fr entry (Setup.Error.Detail); the Portal list's section has Update.Compressed and Update.Executable for ES, FR, HI, ID, IT, JA.

## What was run and what was only read

Run: the plan's verify python (extracted to target/vlog/95-check.py, run with python3 -I over both tasks' languages at once), cargo xtask localize --check (target/vlog/95-c.log), cargo test -p sucrose-portal i18n (38 passed), rtl_ (45 passed, including rtl_update_dialog_mirrors and the Other page Update group test), theme::tests (40 passed, including component_tooltip_labels_fit_in_260_px_in_every_language and no_text_tooltip_outside_theme_text_tip), every_language_resolves_the_required_keys for the Portal and the setup, cargo test -p sucrose-setup i18n (6 passed) and rtl_ (2 passed, rtl_setup_pages_mirror and rtl_uninstall_dialog_mirrors), and cargo xtask ci (exit 0; the test stage counted 4193 passed, 0 failed). No app was started and no real data, network or OS entry was touched. git diff against HEAD shows no change in apps/sucrose, xtask or a legacy file. Only read: the glossary of the legacy files and the 05-94 SUMMARY.

## Deviations from Plan

### Process

**1. Both tasks in one commit.** The 12 locale files and the two review lists were written together, and the review lists hold the marks of all six languages, so one feat commit carries Task 1 and Task 2 (agreed with the orchestrator as acceptable). The plan's two verify commands were run once with all six languages as the "this" set.

**2. Verify run from a file.** The inline python of the verify was written to target/vlog/95-check.py and run as a plain command, because the first inline attempt stalled on a permission prompt and was stopped by the orchestrator (no state change came from it).

No translation or code deviation: none of the plan's rules needed an exception.

## Issues Encountered

- The first verify run stalled (see above). The REPL context was reset once; the written files and review marks were re-checked against the disk before continuing.

## Known Stubs

None.

## Threat Flags

None.

## Next Phase Readiness

05-96 translates KO, MS, NB, NL, PL, PT and 05-97 RO, RU, SV, TR, UK, ZH. After this plan --check lists 12 x 22 = 264 missing keys, all of Round E.

## Self-Check: PASSED

The 12 locale files exist, commit a627acb2 is an ancestor of HEAD, the review lists mark exactly the keys of the six languages.
