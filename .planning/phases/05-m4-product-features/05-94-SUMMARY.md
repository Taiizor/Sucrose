---
phase: 05-m4-product-features
plan: 94
subsystem: i18n
tags: [localization, machine-translation, ar, he, cs, da, de, el, setup, portal]
requires:
  - phase: 05-m4-product-features
    provides: "05-81 Update window keys, 05-83 Update group keys, 05-88..05-90 setup.en.yml and its review list, 05-93 trials"
provides:
  - "sucrose.<xx>.yml of AR, HE, CS, DA, DE, EL with the 22 Round E Portal keys"
  - "setup.<xx>.yml of AR, HE, CS, DA, DE, EL with all 76 setup keys"
  - "the review marks of those six languages in both review lists and the first same-as-english section of the setup review list"
affects: [05-95, 05-96, 05-97, 05-98, 05-99]
status: complete
plan_head_before: 197387a95e956bde9c46213b5e69c17c76a171b5
plan_head_after: fc426dd4858939c84c404191bed24cd635943452
commits: 2
actuals:
  tokens: 31000
  tasks: 2
  commits: 2
tech-stack:
  added: []
  patterns:
    - "setup texts that repeat a Portal consent-window text copy the language's Portal text verbatim (Portal.Consent.* from sucrose.<xx>.yml; switch labels, their descriptions and hints and the Privacy Policy title from the legacy file)"
key-files:
  created:
    - apps/sucrose-setup/locales/setup.ar.yml
    - apps/sucrose-setup/locales/setup.he.yml
    - apps/sucrose-setup/locales/setup.cs.yml
    - apps/sucrose-setup/locales/setup.da.yml
    - apps/sucrose-setup/locales/setup.de.yml
    - apps/sucrose-setup/locales/setup.el.yml
  modified:
    - apps/sucrose-portal/locales/sucrose.ar.yml
    - apps/sucrose-portal/locales/sucrose.he.yml
    - apps/sucrose-portal/locales/sucrose.cs.yml
    - apps/sucrose-portal/locales/sucrose.da.yml
    - apps/sucrose-portal/locales/sucrose.de.yml
    - apps/sucrose-portal/locales/sucrose.el.yml
    - apps/sucrose-portal/translation-review.yml
    - apps/sucrose-setup/translation-review.yml
key-decisions:
  - "Portal.OtherAbout.CheckForUpdates reuses each language's legacy Portal.StoreCard.MenuUpdate text (the English is identical)"
  - "Portal.OtherSettingPage.Update.Compressed (.7z) and .Executable (.exe) stay as written and are listed under same-as-english for all six languages"
  - "The setup names the installer by each language's own word (AR برنامج الإعداد, HE ההתקנה, CS instalace, DA installationen, DE Setup, EL εγκατάσταση); DE keeps Sucrose Setup as the window title"
requirements-completed: []
coverage:
  - id: D1
    description: "AR, HE, CS, DA, DE, EL hold every Round E Portal key and every setup key, with English placeholders kept"
    verification:
      - kind: other
        ref: "target/vlog/94-a-files.txt and target/vlog/94-b-files.txt (the plan's verify script): key sets, review marks, consent pairs, bidi and CR checks"
        status: pass
    human_judgment: true
    rationale: "Machine translations; wording quality is the human review of D-22 (Turkish in 05-99, the other languages by their reviewers)"
duration: 17 min
completed: 2026-12-15
---

# Phase 5 Plan 94: Round E translations AR, HE, CS, DA, DE, EL Summary

**Machine translations of the 22 Round E Portal keys and the 76 setup keys into Arabic, Hebrew, Czech, Danish, German and Greek, marked for review, with the setup's consent texts identical to the Portal's.**

## Performance

- **Duration:** 17 min
- **Started:** 2026-12-15T11:02:00Z
- **Completed:** 2026-12-15T11:19:00Z
- **Tasks:** 2
- **Files modified:** 14 (6 new setup files, 6 Portal locale files, 2 review lists)

## Accomplishments

- Each `sucrose.<xx>.yml` now holds exactly the 474 keys of `sucrose.en.yml` (22 Round E keys appended in English order); no key outside Round E was changed (0 reworded keys: the reworded list is empty).
- Each `setup.<xx>.yml` holds exactly the 76 keys of `setup.en.yml`. 11 keys per language repeat a Portal consent-window text and copy the language's own text (consent pairs checked: 18 per run of three languages, at least 1 per language; the verify found no difference).
- Both review lists mark exactly the keys of each of the six languages (474 Portal, 76 setup). The plan's verify summary lines: Task 1 `round_e=22 reworded=0 setup=76 consent_pairs=18 current=75 exit=1`, Task 2 the same.
- `cargo xtask localize --check` names no file of the six languages; its only remaining problems are 396 = 18 languages x 22 "is missing" lines of the languages 05-95..05-97 translate, and each of them lacks exactly the 22 Round E keys. It exits 1 for that reason alone.

## Task Commits

1. **Task 1: AR, HE, CS** - `d31ffff8` (feat)
2. **Task 2: DA, DE, EL** - `fc426dd4` (feat)

**Plan metadata:** the docs(05-94) commit that holds this SUMMARY, STATE.md and ROADMAP.md.

## Files Created/Modified

See the front matter. Every touched file shows `i/lf w/lf`.

## What was run and what was only read

Run: the plan's verify script of both tasks (extracted from the plan text, run with `python3 -I`) , `cargo xtask localize --check`, `cargo test -p sucrose-portal -- i18n rtl_ component_tooltip_labels no_text_tooltip` (78 passed, among them `rtl_update_dialog_mirrors`, `settings::other::tests::rtl_other_update_group_mirrors`, `theme::tests::component_tooltip_labels_fit_in_260_px_in_every_language`, `i18n::tests::every_language_resolves_the_required_keys`), `cargo test -p sucrose-setup -- i18n rtl_` (8 passed, among them `rtl_setup_pages_mirror`, `rtl_uninstall_dialog_mirrors`), `cargo test -p xtask -- the_committed_locale_files_have_no_problem` before and inside `cargo xtask ci`, and `cargo xtask ci` (exit 0 on the second run) and `cargo test --workspace --no-fail-fast` (4193 passed, 0 failed, 141 ignored). Only read: nothing claimed as verified without a run; the translations themselves are unreviewed machine text and no window was opened in these languages (the RTL and width tests lay out the strings, they do not judge the wording).

## Decisions Made

See key-decisions. No decision id was taken (D-063..D-066 belong to other plans).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Needed a same-as-english section for the setup review list**
- **Found during:** Task 2 (`localize --check`)
- **Issue:** the check reported four setup texts that equal English: DA `Setup.Done.Start` (Start Sucrose) and `Setup.Error.Detail` (Version ...), DE `Setup.Error.Detail` and `Setup.WindowTitle` (Sucrose Setup). They are correct words in those languages, and the setup review list had no `same-as-english:` section yet.
- **Fix:** created the section in `apps/sucrose-setup/translation-review.yml` with those four keys; re-ran `--review-mark` for DA and DE and confirmed the section survives it.
- **Files modified:** apps/sucrose-setup/translation-review.yml
- **Committed in:** fc426dd4

---

**Total deviations:** 1 auto-fixed (1 blocking). **Impact:** none beyond the review list; the plan already allowed same-as-english entries and asked the SUMMARY to give the reason.

## same-as-english entries and their reasons

- All six languages, Portal: `Portal.OtherSettingPage.Update.Compressed` (.7z) and `Portal.OtherSettingPage.Update.Executable` (.exe) are file extensions shown after the legacy option name.
- DA setup: `Setup.Done.Start` ("Start Sucrose" is the Danish verb too) and `Setup.Error.Detail` (Version %{version}, ...). DE setup: `Setup.Error.Detail` and `Setup.WindowTitle` ("Sucrose Setup", Setup is the German loanword).

## Issues Encountered

- `cargo xtask ci` first stopped at `a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once` (apps/sucrose/tests/portal.rs, the known load-sensitive 1.5 s bound). Run alone it passed; the next `cargo xtask ci` and `cargo test --workspace --no-fail-fast` were green. No file of this plan is involved.
- The Hebrew legacy file triggered an invisible-character note from the read hook; no legacy text was changed, and the verify found no bidi control character or CR in any file this plan touched (the Hebrew consent copies included).

## Names later plans rely on

- `apps/sucrose-setup/translation-review.yml` now has a `same-as-english:` section (05-95..05-97 add their languages to it if a setup text equals English; the layout is the Portal list's: `  <xx>:` then `    - "key"`).
- Reusable helper words for the remaining languages are the ones of this plan: the setup's consent keys copy `Portal.Consent.Title/Body/SearchText/Note`, `Portal.OtherSettingPage.ReportData` and `StatisticsData` with their `.Description` and `.Hint` (legacy) and `Portal.OtherAbout.PrivacyPolicy` (legacy) for `Setup.Consent.*`; the `Portal.OtherAbout.CheckForUpdates` text equals `Portal.StoreCard.MenuUpdate` of the legacy file.
- No other new public name.

## Next Phase Readiness

05-95 (ES, FR, HI, ID, IT, JA) is next; the `--check` remaining problems drop by six languages each plan. `AWAITING_TRANSLATION` of xtask is untouched (05-98 removes it).

## Threat Flags

None.

## Known Stubs

None.

## Self-Check: PASSED

- 14 files of the front matter exist (6 setup files created, 8 modified); `d31ffff8` and `fc426dd4` are ancestors of HEAD; `git diff --quiet HEAD -- apps/sucrose xtask` and the legacy files: clean.

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-15*
