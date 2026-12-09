---
phase: 05-m4-product-features
plan: 53
subsystem: i18n
tags: [localization, machine-translation, review-marks]
requires:
  - phase: 05-m4-product-features
    provides: "05-52 translated the 93 Rust-only Round C keys in twelve languages; 05-38..05-51 hold every Round C English key"
provides:
  - "The 93 Rust-only Round C Portal keys in KO, MS, NB, NL, PL, PT, RO, RU, SV, TR, UK and ZH"
  - "Review marks (text hashes) for those 1116 texts in apps/sucrose-portal/translation-review.yml"
  - "cargo xtask localize --check exits 0 for all 24 Rust-only language files; the awaited-translation filter of the locale test is gone"
affects: [05-54]
requirements-completed: []
actuals:
  tokens: 52000
  tasks: 2
  commits: 3
plan_head_before: 08ec53674e0de8ee09a3e1bfdf703b57ee4c221f
plan_head_after: 3dc14995753815f56c3fbe9afb552af81f602606
tech-stack:
  added: []
  patterns: ["Round C machine translations appended in English key order, one review mark per text"]
key-files:
  created: []
  modified:
    - apps/sucrose-portal/locales/sucrose.ko.yml
    - apps/sucrose-portal/locales/sucrose.ms.yml
    - apps/sucrose-portal/locales/sucrose.nb.yml
    - apps/sucrose-portal/locales/sucrose.nl.yml
    - apps/sucrose-portal/locales/sucrose.pl.yml
    - apps/sucrose-portal/locales/sucrose.pt.yml
    - apps/sucrose-portal/locales/sucrose.ro.yml
    - apps/sucrose-portal/locales/sucrose.ru.yml
    - apps/sucrose-portal/locales/sucrose.sv.yml
    - apps/sucrose-portal/locales/sucrose.tr.yml
    - apps/sucrose-portal/locales/sucrose.uk.yml
    - apps/sucrose-portal/locales/sucrose.zh.yml
    - apps/sucrose-portal/translation-review.yml
    - xtask/src/localize.rs
key-decisions:
  - "Theme, wallpaper, library, store, folder and file words follow each language's legacy glossary and its Round B Rust-only texts; the bin name goes through the same grammatical frame as the Round B texts (KO \"%{bin}으로\", NL \"naar de\", PL \"do folderu\", PT \"para a\", RO \"în folderul „…”\", RU/UK \"в/до папки «…»\", TR \"%{bin} içine\", ZH \"移至\")"
  - "Portal.Enum.CompatibilityType.Access is the language's legacy line of 524e44e4, copied unchanged; UnforeseenConsequences is a translation of the new English sentence"
  - "The Guard.Reason.* texts are written as clauses that follow the language's 'because' in Guard.Refused (KO reasons end in '이기', TR reasons start with 'bu', NL reasons are subordinate clauses)"
status: complete
---

# Phase 5 Plan 53: Round C machine translations of the other twelve languages Summary

**The 93 Rust-only Round C Portal keys are machine translated into KO, MS, NB, NL, PL, PT, RO, RU, SV, TR, UK and ZH and marked for review, so no Rust-only language file misses a key and `cargo xtask localize --check` exits 0 again; the test-only awaited-translation filter is removed.**

## Performance

- **Duration:** about 14 min
- **Started:** 2026-12-09T11:32:00Z
- **Completed:** 2026-12-09T11:47:00Z
- **Tasks:** 2 (plus the orchestrator's chore commit)
- **Files modified:** 14

## Accomplishments

- 93 keys per language added in the English key order to the twelve language files (1116 texts); every `%{name}` placeholder kept (checked per key against the English text before writing); no bidirectional control character, no CR, no quote or backslash inside a text.
- `cargo xtask localize --review-mark <xx>` run for each language: 1116 new hashes in `apps/sucrose-portal/translation-review.yml` (no existing mark changed).
- `Portal.Enum.CompatibilityType.Access` equals the legacy line of 524e44e4 in all twelve languages; `UnforeseenConsequences` is a new translation in all twelve.
- Translations per language: KO 93, MS 93, NB 93, NL 93, PL 93, PT 93, RO 93, RU 93, SV 93, TR 93, UK 93, ZH 93 (92 translated texts each plus the copied Access line; identical English sources such as Playing/DeletePlaying and the two "Choose Another File" keys carry identical translations).
- No text equals the English one, so nothing was added under `same-as-english:`.

## Task Commits

1. **Task 1: KO, MS, NB** - `f635bf1a` (feat)
2. **Task 2: NL, PL, PT, RO, RU, SV, TR, UK, ZH** - `c97f9d25` (feat)
3. **Orchestrator chore: empty the awaited-translation list** - `3dc14995` (chore)

**Plan metadata:** the docs(05-53) commit after this file.

## Glossary choices (against the legacy texts, with the reason)

- **KO:** author is the legacy 저자 (not 작성자); video is the legacy 비디오 in running text; Review Theme 테마 검토 and Publish Theme 테마 게시 follow the legacy dialog titles.
- **MS:** Create Theme is "Buat Tema" (legacy "Buat Kertas Dinding" verb, the legacy title "Ciptaan Tema" is a noun); wallpaper "kertas dinding" (legacy), not the "wallpaper" some Round B texts use.
- **NB:** sentence case as the Round B nb texts; tags are "merker" (legacy); application is "program" (legacy "Programfil").
- **NL:** informal "je" as Round B; sentence case; theme "thema".
- **PL:** sentence case; the Create Wallpaper label is quoted as the legacy "Utwórz Tapetę"; the unpersonal "Zapis w folderze biblioteki nie powiódł się" avoids a gendered Sucrose verb; "dla: %{language}" keeps the language name in the nominative.
- **PT:** Delete Theme is "Excluir tema" (the legacy ThemeDelete title and Personal row use "Excluir"; the "Eliminar" of b8050678 is the verb of the Property delete tooltips only); upload is "carregar" and sharing "compartilhar" as the legacy texts.
- **RO:** polite plural imperatives for sentences, second-person singular for buttons (as the Round B Reload Store button); the legacy label "Crează Tapet" is quoted as written in the legacy file.
- **RU / UK:** the bin is quoted in the nominative inside "папку/папки «…»" as the Round B texts; "обои/шпалери" plural agreement; title word "название" (RU) and "заголовок" (UK) as the legacy rows.
- **SV:** "Recensera tema" is the legacy verb; "rubrik" is the legacy title word.
- **TR:** quotes the "Duvar Kağıdı Oluştur" label before "seçeneğini" (95a96cc9); `Sucrose'ye` / `Sucrose,` inflection as the legacy texts; Title Case for buttons as Round B; "karşıya yükle" (legacy) for upload; diacritics checked in every text. The maintainer reviews it in 05-54.
- **ZH:** no spaces between Chinese and Latin text or placeholders, as Round B; 您 as the legacy texts.

## Names later plans rely on

- **Removed** from the tests of `xtask/src/localize.rs` (the orchestrator's instruction, not in the plan's files_modified): `AWAITING_TRANSLATION`, `is_awaiting_translation`, `an_awaited_translation_is_told_from_any_other_problem`. `the_committed_locale_files_have_no_problem` is the plain `problems(&root, target).unwrap()` + `is_empty()` check again. A later Round C plan that adds a Portal key must now translate it in all 24 languages in the same change, or `cargo xtask ci` fails.
- No new public name or test name.

## Deviations from Plan

### Orchestrator instruction

**1. [Orchestrator] Removed the test-only awaited-translation list**
- **Found during:** after Task 2
- **Issue:** the list (restored by the orchestrator in 1ee091d7) would hide a future missing key.
- **Fix:** removed `AWAITING_TRANSLATION`, `is_awaiting_translation` and its test; restored the plain locale test, as 2e807a24 did for Round B. `xtask/src/localize.rs` is not in the plan's `files_modified`.
- **Verification:** `cargo test -p xtask localize` 32 passed; `cargo xtask ci` exit 0.
- **Commit:** `3dc14995`

### Tool behaviour worth knowing

**2. [Rule 1 - Bug] `cargo xtask localize --review-mark tr` marks the cleared Turkish service texts again**
- **Found during:** Task 2
- **Issue:** besides the Portal list, `--review-mark <xx>` also writes `apps/sucrose/translation-review.yml`; for `tr` it added a section of 34 service keys that the maintainer had cleared (376a6e1b). The plan's prohibition says an already reviewed key is not changed.
- **Fix:** reverted that file with `git checkout -- apps/sucrose/translation-review.yml` before the commit; the Portal list gained only the 93 new Turkish marks. The service review list of this plan's commits is unchanged.
- **Out of scope:** the tool should only mark new keys; not changed here.

---

**Total deviations:** 1 orchestrator instruction, 1 tool quirk handled. **Impact on plan:** none.

## Issues Encountered

None.

## Verification

What ran:
- `cargo xtask localize --check` after each task: Task 1 gave exactly the missing-key lines of the nine languages not yet done (837) and none for KO, MS, NB; after Task 2 exit 0 with 50 "is current" lines and nothing else.
- `cargo test -p sucrose-portal i18n`: 38 passed, 0 failed (both tasks).
- The per-language Access equality, UnforeseenConsequences difference, no-CR, create/drop key and review-entry checks of the plan's verify commands (run as the same shell checks for all twelve languages), and the bidi scan: all clean.
- `cargo xtask ci` (fmt, clippy -D warnings, tests): exit 0; 3651 tests passed, 0 failed in the logged run.
- `git ls-files --eol` over the 14 touched files: all `i/lf w/lf`.

What I only read: the translations themselves are machine translations judged by reading against the legacy glossary; no native-speaker review, and no window was opened or captured (no UI run, as the plan has none).

## Known Stubs

None.

## Threat Flags

None. (T-05-110: placeholders checked by `--check` and per key before writing; every text marked for review.)

## Next Phase Readiness

05-54 (the Round C run) can show every Round C surface in all 25 languages; the maintainer reviews the Turkish texts there (the `tr:` marks of the Portal review list are the review set).

---
*Phase: 05-m4-product-features*
*Completed: 2026-12-09*

## Self-Check: PASSED

- Commits `f635bf1a`, `c97f9d25`, `3dc14995` are ancestors of HEAD; the 12 language files, the review list and `xtask/src/localize.rs` exist and are modified as listed.
