---
phase: 05-m4-product-features
plan: 31
subsystem: i18n
tags: [localization, machine-translation, store, report, rtl]

requires:
  - phase: 05-m4-product-features
    provides: "05-23 and 05-29 Round B English keys (Portal.StorePage., Portal.BrokenStorePage., Portal.UnknownStorePage., Portal.ThemeReport.) and Portal.StorePage.MenuReport; 05-01 localize --review-mark and --check"
provides:
  - "the 29 Round B Rust-only keys in AR, HE, CS, DA, DE, EL, ES, FR, HI, ID, IT, JA, each marked for review"
affects: [05-32, 05-33]

actuals:
  tokens: 40000
  tasks: 2
  commits: 2
commits: 2
plan_head_before: a2036d1c2204e5d868bfb3b94b2107d8ea4042e7
plan_head_after: ba853cf415867cb5ed059294c201a0bc5f3d0631

tech-stack:
  added: []
  patterns: ["a machine translation of a Rust-only key is appended in English file order and marked with localize --review-mark <xx>"]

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
  - "Hebrew uses the verb for install that means install (התקן) and the word for store used by the legacy store tip (חנות), not the legacy Install and Area.Store strings, which mean upload and shopping center"
  - "German calls the store Themenladen (the legacy store tip) in the new strings; the legacy Area.Store word (Geschäft) is a generic shop"

patterns-established:
  - "Formal address follows the legacy file of each language (Sie, usted, Anda, vous; informal tu in IT because the legacy uses the impersonal imperative)"

requirements-completed: []

coverage:
  - id: D1
    description: "The 29 Round B Rust-only keys exist in the twelve language files with the English placeholders kept, and every one is marked for review"
    requirement: UI-06
    verification:
      - kind: integration
        ref: "cargo -q xtask localize --check (the plan's two verify commands, exit 0; only the 05-32 languages report missing keys)"
        status: pass
      - kind: unit
        ref: "cargo test -p sucrose-portal i18n"
        status: pass
    human_judgment: true
    rationale: "Machine translations; reading them is the maintainer's review (D-22) and the RTL look of Arabic and Hebrew is 05-33's eye check"

duration: 7min
completed: 2026-12-07
status: complete
---

# Phase 5 Plan 31: Round B store translations, first twelve languages Summary

**Machine translations of the 29 Round B store, broken/unknown page and report-dialog keys into AR, HE, CS, DA, DE, EL, ES, FR, HI, ID, IT and JA, kept as legacy-glossary-consistent text and marked for review.**

## Performance

- **Duration:** about 7 min
- **Started:** 2026-12-07T21:45:00Z (approximate)
- **Completed:** 2026-12-07T21:53:00Z
- **Tasks:** 2
- **Files modified:** 13

## Accomplishments
- 29 keys per language (348 texts): Portal.BrokenStorePage.DescriptionText, Portal.UnknownStorePage.DescriptionText, 15 Portal.StorePage.* keys (including MenuReport) and 12 Portal.ThemeReport.* keys (including Sent). The per-key placeholders (%{title}, %{percent}, %{reason}) were compared with English by script for all twelve languages before writing: no mismatch.
- Every key is marked in translation-review.yml with the hash of its text (localize --review-mark, per language: 245 portal keys).
- No text equals English, so no same-as-english entry was added for any language.
- The only remaining `localize --check` reports are the Round B keys in the twelve languages 05-32 translates (KO, MS, NB, NL, PL, PT, RO, RU, SV, TR, UK, ZH); `AWAITING_TRANSLATION` in xtask/src/localize.rs is untouched.

## Task Commits

1. **Task 1: AR, HE, CS** - `d9fd2d37` (feat)
2. **Task 2: DA, DE, EL, ES, FR, HI, ID, IT, JA** - `ba853cf4` (feat)

**Plan metadata:** the docs(05-31) commit that follows this file.

## Files Created/Modified
- `apps/sucrose-portal/locales/sucrose.<xx>.yml` (12 files) - 29 appended keys each, in the English file order
- `apps/sucrose-portal/translation-review.yml` - the review marks of the 348 new texts

## Decisions Made
- Terms against the legacy glossary, with the reason: Hebrew Install is התקן (legacy Portal.StoreCard.MenuInstall "העלה" means upload) and the store is חנות (legacy Portal.Area.Store "מרכז קניות" means shopping center; the legacy store tip already says חנות נושא); Hebrew report noun is דוח and verb דווח as in the legacy sending message. German uses Themenladen (legacy MenuStoreTip) instead of Geschäft. Arabic keeps the legacy spelling السِمة for "theme". Hindi uses पुस्तकालय for library as the legacy does. All other terms follow the legacy file of the language (store, install, report, incompatible, additional notes, e-mail address).
- Czech writes the percent sign after a space (%{percent} %) and French too, as the languages do; the placeholder itself is unchanged.
- Arabic and Hebrew are plain text in their script with no bidirectional control characters (05-03's bidi_wrap adds the isolates at run time).

## Deviations from Plan

None - plan executed exactly as written.

## Issues Encountered
None.

## What was run and what was only read
- Run: `cargo xtask localize --review-mark <xx>` for the twelve languages; the plan's two `<automated>` verify commands (both exit 0: the strict `localize --check` filter and `cargo test -p sucrose-portal i18n` with a non-zero pass count, the store and report keys and the review entries per language); `git ls-files --eol` shows i/lf w/lf for all 13 files; `cargo xtask ci` (fmt, clippy, test) exit 0.
- Only read: the translations were written by the executor as machine translations and not reviewed by a native speaker (D-22); no window was drawn, so the Arabic and Hebrew look of these strings is not checked here (05-33's eye check).

## Names later plans rely on

No name was renamed or added. For 05-32: after this plan `localize --check` lists exactly 29 missing keys for each of KO, MS, NB, NL, PL, PT, RO, RU, SV, TR, UK, ZH, which are the keys of `AWAITING_TRANSLATION` plus `Portal.StorePage.MenuReport`; the same list in English file order is the order used in these files.

## Complete rule

This plan marks no requirement: `requirements-completed: []` (UI-06 is marked by 05-33 after the A2 isolate capture and the Arabic and Hebrew eye checks).

## Next Phase Readiness
05-32 translates the same 29 keys into the other twelve languages, empties `AWAITING_TRANSLATION` and the Rust-only languages then have every key.

## Self-Check: PASSED
- Commits d9fd2d37 and ba853cf4 exist on develop-rust; all 13 files exist and are LF.
