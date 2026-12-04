---
phase: 05-m4-product-features
plan: 14
subsystem: i18n
tags: [localization, machine-translation, rust-i18n, review-list, d-22]
requires:
  - phase: 05-m4-product-features
    provides: "05-01 localize xtask with review marks and same-as-english, 05-06 service locale set, 05-13 last Round A English keys"
provides:
  - "AR, HE, CS, DA, DE and EL texts for all 214 Portal keys and 31 service keys of the English Rust-only files"
  - "review marks (hash of each text) for those 6 languages in both translation-review.yml files"
affects: [05-15, 05-16, 05-17, 05-18]
actuals:
  tokens: 36000
  tasks: 2
  commits: 3
plan_head_before: 5b2956b06ef539f0da28c87a552e1c33b9a41ab3
plan_head_after: c722034aedf90ea4b9d80034ddc5c9fb7fd50c86
tech-stack:
  added: []
  patterns: ["hand-written Rust-only locale file per language, same key order as English", "same-as-english allowance list for names and words that stay as they are"]
key-files:
  created:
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
  modified:
    - apps/sucrose/src/i18n.rs
    - apps/sucrose-portal/src/i18n.rs
    - docs/FEATURES.md
    - docs/GPUI.md
key-decisions:
  - "Terms follow the legacy translations of each language (wallpaper, theme, library, startup mode names, Light and Heavy); Hebrew keeps the legacy labels Normal, 'Scheduler' and Light as the UI shows them so a sentence names the label the user sees"
  - "German uses Bildschirm for every monitor text so no text equals the English one; Greek writes the byte units in Greek script"
requirements-completed: []
duration: 19 min
completed: 2026-12-04
status: complete
---

# Phase 5 Plan 14: Machine translations AR, HE, CS, DA, DE, EL Summary

**Machine translations of every Rust-only Portal (214) and service (31) string into Arabic, Hebrew, Czech, Danish, German and Greek, each key marked for review by its text hash, with `cargo xtask localize --check` clean.**

## Performance

- **Duration:** 19 min
- **Tasks:** 2
- **Files:** 12 locale files and 2 review lists created, 4 files modified

## Accomplishments

- Per language: 214 keys in `sucrose.<xx>.yml` and 31 keys in `service.<xx>.yml`, same order and same placeholders as English (a script checked the placeholder set of every line before the files were written; `--check` checked it again). 245 keys x 6 languages = 1470 texts.
- `cargo xtask localize --review-mark <xx>` run for all six; each language has 214 marks in the Portal review list and 31 in the service one.
- The English Rust-only files had 214 and 31 keys at HEAD (the plan estimated about 240 in total); every key is translated, including the keys the reviews of 05-06 to 05-13 added (ApplicationStartup.TaskDisabled, NoTask, UacRefusedLeave, the Service.Condition, Service.Reason and Service.Hint keys, BackgroundImage.Failed and the shared WallpaperSettingPage.NotSupported with its final period).
- Legacy files of the same language were the glossary. Terms chosen against it, with the reason: Arabic and Hebrew without vowel marks (the legacy files carry them; plain text is easier to review); Czech "Knihovna" for library (legacy has the Slovak form "Knižnice" in one key, "Knihovny" in another); German "Bildschirm" everywhere for a monitor (legacy has both Monitor and Bildschirm; "Monitor %{number}" would equal the English text) and "Theme" for a theme as legacy does; Greek "Πρόγραμμα απόδοσης" for Renderer because "Μηχανή" is already the engine; Hebrew "Normal", "שעון עצר" (Scheduler) and "אור" (Light) copy the legacy labels the Portal shows, although the last two are weak translations, so the sentences that name them match the buttons (a reviewer should fix the label and the sentence together).
- Texts that equal English were written with a named allowance in `same-as-english` (the review list, with the reason here): **all six** Portal.StatusBar.MemoryPortal ("Portal", a component name) and Portal.WallpaperSettingPage.SmartScreen ("WebView2 SmartScreen", a Microsoft product name); **CS** Portal.DisplayPreferences.Monitor, Property.Chip.Playing and Launcher.CustomizeMonitor (the Czech word is "Monitor"), Portal.Enum.StorageType.Bit, Portal.WallpaperSettingPage.Type.Video and Type.Web (the Czech words are Bit, Video, Web); **DA and DE** the byte units Bit, Byte, Kilobyte, Megabyte, Gigabyte, Terabyte, Petabyte, Exabyte, Yottabyte (the same words), Portal.WallpaperSettingPage.Engine.Version ("Version %{version}"), Type.Video, Type.Web, Portal.EngineInstall.Prerequisite.VcRedist ("Microsoft Visual C++ Redistributable", the product name); **DE** also Portal.StatusBar.MemoryRenderer ("Renderer", the German word) and Service.Condition.Remote ("Remote Desktop", as the legacy German text); **EL** VcRedist and Type.Web. The 05-01 allowances (UNTRANSLATED_NAMES, legacy keeps the text) covered GIF, URL, YouTube, the engine names and the placeholder-only texts (the PausedBy and ClosedBy sentences, the keys whose English text holds only placeholders and punctuation).
- Arabic and Hebrew files hold no bidirectional control character (the writer script refuses one: a first Arabic draft had U+200F in one text and it was removed before the commit).

## Task Commits

1. **Task 1 (tracer): AR, HE, CS** - `3e2fe6c7` (feat)
2. **Task 2: DA, DE, EL** - `3f63c79f` (feat)
3. **Docs** - `c722034a` (docs: FEATURES.md rows 88, 137 and 144, GPUI.md i18n note)

## Verification (what ran)

- `cargo xtask localize --check`: clean after task 1 (with only ar, he, cs present, the da, de, el files set aside under the scratch folder meanwhile) and clean after task 2.
- `cargo test -p sucrose-portal i18n`: 20 passed. `cargo test -p sucrose i18n`: 11 passed (both after a forced rebuild, see Deviation 1).
- `cargo fmt --all -- --check` clean; `cargo xtask ci` (fmt, clippy -D warnings, test) exit 0; its log shows 78 suites, 3085 tests passed, 0 failed.
- Task 1 capture: scratch data folder `target/translate/ar` (synth-library with General.Culture AR), service `--no-portal` and Portal `--no-focus GeneralSetting` from the target/debug binaries built after the files were written, PrintWindow of the Portal window only, both processes stopped (tasklist shows none). Log lines: `language applied code="ar" direction=Rtl` (Portal) and `service language applied code="ar"` (service). `target/translate/ar-general.png` is newer than `target/debug/sucrose-portal.exe`.
- What the capture shows (looked at): the General page in the mirrored layout (tabs, rows, controls and the Back arrow on the right-hand side as in RTL). The text order is the known open limit (the pinned GPUI draws Arabic runs in logical order on Windows, so the words read backwards); I do not claim the Arabic is shaped or ordered correctly, and whether the translation reads well is for the review marks. No English text of the settings rows is left; English still visible is outside this plan: the window title "Sucrose Wallpaper Engine" (a product name), "Rust" and "Pre-Release" in the status bar, and the status bar quote, which was a Greek proverb in this run (the quote list is not a locale key). Not run: a capture in HE, CS, DA, DE or EL; the translations of those five were checked by `--check` and the tests only. Not read by a person in any language.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] A locale file that is only added does not make cargo rebuild the Portal**
- **Found during:** Task 1 (the first `cargo build` after the files existed rebuilt only the service; the Portal binary was older than the files)
- **Issue:** `rust_i18n::i18n!` embeds the locale files at compile time; the Portal has no build.rs, so adding files triggers nothing, and the i18n tests and a capture would run against the old embed (the plan's "build after the files were written" is not enough).
- **Fix:** touched `apps/sucrose-portal/src/main.rs` and `apps/sucrose/src/main.rs` (no content change) before the build and the tests; recorded the gotcha in docs/GPUI.md. A build.rs with rerun-if-changed for the Portal would remove the trap (not done: outside this plan; the service already has one).
- **Commit:** c722034a

**2. [Rule 1 - Bug] The service test "a key only English has reads in English in every language" became false**
- **Found during:** Task 1 (the forced rebuild made `cargo test -p sucrose i18n` fail: Launcher.WallCloseAll now has Arabic text)
- **Fix:** the test now asks for English where a language has no `service.<xx>.yml` and for a text of its own where the file exists, so 05-15 to 05-17 do not break it again. Renamed `a_key_reads_in_english_in_a_language_without_a_rust_only_file_and_in_its_own_text_in_one_with_it`. A stale comment in the Portal i18n tests ("English fallback until 05-14") was reworded.
- **Files modified:** apps/sucrose/src/i18n.rs, apps/sucrose-portal/src/i18n.rs
- **Commit:** 3e2fe6c7

**3. [Rule 1 - Bug] docs/FEATURES.md said the Rust-only strings stay English until 05-14..05-17**
- **Fix:** rows 88, 137 and 144 now say which six languages have their texts. **Commit:** c722034a

**Total deviations:** 3 auto-fixed. **Impact:** none on scope; the first one matters for 05-15 to 05-17 (touch main.rs before building).

## Names later plans rely on

No name was renamed or moved. New names: the two review lists keep their paths; the service test above got a new name (nothing refers to it).

## Issues Encountered

- My helper that adds the `same-as-english` entries once wrote the section header on the same line as the last mark; `--review-mark` then failed with "line 649 is not understood". Repaired before the commit of task 2; the committed files were rewritten by `xtask`.

## Known Stubs

None. (The Arabic and Hebrew word order limit on Windows is the open GPUI limit, not a stub of this plan.)

## Threat Flags

None. T-05-28: `--check` refused placeholder and key-set differences; the texts are drawn as plain text; every key is marked for review.

## Next Phase Readiness

05-15 (ES, FR, HI, ID, IT, JA) can use the same flow. Notes for it: touch `apps/sucrose-portal/src/main.rs` before the build or test that must see a new file; write `same-as-english` entries before `--review-mark` or after, but keep a newline between the last mark and the header if a script writes them; keep `x` in "%{width} x %{height}" out of the translation (the sign "×" is not a letter, so no allowance is needed). UI-06 is partial in Round A (05-14 translated 6 of 24 languages) and completes in 05-18: `requirements-completed` stays empty.

## Self-Check: PASSED

- The 12 locale files and both review lists exist and show `i/lf w/lf`; commits 3e2fe6c7, 3f63c79f and c722034a are ancestors of HEAD.
