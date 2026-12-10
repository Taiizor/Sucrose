---
phase: 05-m4-product-features
plan: 73
subsystem: i18n
tags: [localization, machine-translation, ko, ms, nb, nl, pl, pt, review-marks]

requires:
  - phase: 05-m4-product-features
    provides: Round D English keys (05-55..05-70) in sucrose.en.yml and service.en.yml; 05-71 and 05-72 translations
provides:
  - Machine translations of every Round D Rust-only Portal and service key in KO, MS, NB, NL, PL, PT
  - Review marks (machine translation, needs review) for those keys in both review lists
affects: [05-74, 05-75]

actuals:
  tokens: 60000
  tasks: 2
  commits: 2
plan_head_before: 330fcb896681e09e914006103ccc44fe0b799a5a
plan_head_after: 16307eed8aa925a3f5e3bb0416a3f482f1dcb5d6

tech-stack:
  added: []
  patterns: ["flat dotted YAML keys appended in English order; one translated line per missing key; review marks re-recorded per language"]

key-files:
  created: []
  modified:
    - apps/sucrose-portal/locales/sucrose.ko.yml
    - apps/sucrose-portal/locales/sucrose.ms.yml
    - apps/sucrose-portal/locales/sucrose.nb.yml
    - apps/sucrose-portal/locales/sucrose.nl.yml
    - apps/sucrose-portal/locales/sucrose.pl.yml
    - apps/sucrose-portal/locales/sucrose.pt.yml
    - apps/sucrose/locales/service.ko.yml
    - apps/sucrose/locales/service.ms.yml
    - apps/sucrose/locales/service.nb.yml
    - apps/sucrose/locales/service.nl.yml
    - apps/sucrose/locales/service.pl.yml
    - apps/sucrose/locales/service.pt.yml
    - apps/sucrose-portal/translation-review.yml
    - apps/sucrose/translation-review.yml

key-decisions:
  - "Each language reuses the term of its own Rust-only and legacy texts: PL says motyw and folder %{bin}, PT says o Sucrose and a %{bin}, NL says dienst, herstellen (restore) vs opnieuw instellen (reset) and je, NB says bakgrunn and gjenopprett, MS says wallpaper and fail harian, KO says 스토어 and %{bin}으로"
  - "Time units: KO 시간/분/초, MS j/min/s, NB t/min/s, NL u/min/s, PL godz./min/s, PT h/min/s; the units equal to English are listed under same-as-english"

patterns-established:
  - "same-as-english entries are added in sorted order inside the language's block before the review mark is re-recorded"

requirements-completed: []

duration: 14min
completed: 2026-12-10
status: complete
---

# Phase 5 Plan 73: KO, MS, NB, NL, PL, PT Translations Summary

**Machine translations of all 114 Round D Portal keys and 2 service keys into Korean, Malay, Norwegian, Dutch, Polish and Portuguese, review-marked, with the eleven reworded legacy keys translated from their new English text.**

## Performance

- **Duration:** 14 min
- **Tasks:** 2
- **Files modified:** 14 (12 locale files, 2 review lists)

## Accomplishments

- Each of the six languages has the 114 Portal keys and 2 service keys (Portal.TrayIcon.RendererNotice, Portal.TrayIcon.ServiceNotice) that `cargo xtask localize --check` reported missing, as flat dotted double-quoted YAML in English order.
- `Sucrose` and `Discord` stay in every key that names them, every `%{name}` placeholder is kept (checked by a script over all 6 x 116 texts), and no bidirectional control character or carriage return was written.
- The eleven reworded legacy keys (`Portal.WallpaperCycling.List.Reset` and ten `Portal.SystemSettingPage.*`) carry a translation of the new English text; the plan's verify compared them with each language's legacy XAML line (only Access.Message equals the legacy line in meaning, as the plan's compare list excludes it).
- The consent, privacy and "nothing is sent until you choose" texts are translated completely and plainly.
- Review marks re-recorded for ko, ms, nb, nl, pl, pt in both review lists (`cargo xtask localize --review-mark <xx>`); same-as-english entries added for the short units equal to English: ms and nb and nl and pl Minutes and Seconds, pt Hours, Minutes and Seconds.
- `cargo xtask localize --check` now reports nothing for the six languages; its only reports are the 116 Round D keys still missing in RO, RU, SV, TR, UK, ZH (05-74).

## Task Commits

1. **Task 1: KO, MS, NB** - `5b77aa65` (feat)
2. **Task 2: NL, PL, PT** - `16307eed` (feat)

**Plan metadata:** the docs(05-73) commit that holds this SUMMARY, STATE.md and ROADMAP.md.

## Verification

Run (not only read):
- The plan's two `<automated>` verifies, each exit 0: base/round-D key sets, `--check` line shapes, the three Portal i18n tests, the service i18n test, the review-entry greps, the bidi/CR scan, the reworded-key and old-key-unchanged scan.
- `cargo test -p sucrose-portal i18n` (38 passed, 0 failed) after each task, which holds the legacy-word pins (the 05-72 lesson).
- `cargo xtask ci` (fmt, clippy -D warnings, tests): exit 0, 3880 passed, 0 failed across the workspace.
- Nothing here was read only: no app was started, no desktop window, no network, no clipboard or dialog was touched (locale files only).

## Files Created/Modified

See key-files; the Portal locale files each gain 114 lines, the service files 2, the review lists about 350 and 6 lines.

## Decisions Made

Terminology follows each language's existing Rust-only and legacy texts (see key-decisions). Option names the English text quotes by meaning (Expand Across Screens, Duplicate Same Wallpaper, Separate Wallpaper per Screen) use the Portal's own labels per language; PL quotes them. The Recycle Bin comes in through `%{bin}` only.

## Deviations from Plan

None - plan executed exactly as written. The orchestrator's AWAITING_TRANSLATION instruction needed no append: the six languages are fully translated, so no new key was added to xtask/src/localize.rs.

## Issues Encountered

None. `--check` first asked for same-as-english entries for the unit keys that equal English; they were added as the plan allows.

## Names later plans rely on

No name, key or test was renamed or added. The review lists now hold ko, ms, nb, nl, pl, pt entries for the Round D keys; 05-74 translates RO, RU, SV, TR, UK, ZH and 05-75 clears the Turkish marks after the review.

## Known Stubs

None.

## Threat Flags

None.

## Next Phase Readiness

Ready for 05-74 (RO, RU, SV, TR, UK, ZH machine translations); the English keys and the Portal i18n tests are unchanged.

## Self-Check: PASSED

- Commits 5b77aa65 and 16307eed are in HEAD; the 12 locale files and both review lists exist and are LF.
