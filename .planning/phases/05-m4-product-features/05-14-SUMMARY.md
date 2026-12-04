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
  - "Terms follow the legacy translations of each language (wallpaper, theme, library, startup mode names, rule names, Light and Heavy), apart from the exceptions named with their reason under Accomplishments; Hebrew keeps the legacy labels Normal, 'Scheduler' and Light as the UI shows them so a sentence names the label the user sees"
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
- Legacy files of the same language were the glossary. Terms chosen against it, with the reason: Arabic and Hebrew without vowel marks (the legacy files carry them; plain text is easier to review); Czech "Knihovna" for library (legacy has the Slovak form "Knižnice" in one key, "Knihovny" in another); German "Bildschirm" everywhere for a monitor (legacy has both Monitor and Bildschirm; "Monitor %{number}" would equal the English text) and "Theme" for a theme as legacy does; Greek "Πρόγραμμα απόδοσης" for Renderer because "Μηχανή" is already the engine; Hebrew "Normal", "שעון עצר" (Scheduler) and "אור" (Light) copy the legacy labels the Portal shows, although the last two are weak translations, so the sentences that name them match the buttons (a reviewer should fix the label and the sentence together); German "Akkusparmodus" for the Battery Saver rule in the tray (Service.Condition.BatterySaver), because the legacy row titles of Sleep and Battery Saver are both "Energiesparmodus" and the tray would name two rules alike; Greek "Λειτουργία πλήρους οθόνης" for the Full Screen Mode rule (the tray and the scope description), because the legacy row title "Λειτουργία Πλήρης Οθόνης" has the nominative where Greek needs the genitive; Arabic, Hebrew and Greek write the type names Video and Application in their own words (فيديو and تطبيق, וידאו and אפליקציה, Βίντεο and Εφαρμογή) and Arabic also Web ("ويب", as its other Web texts do), while the legacy engine row titles keep them in Latin (native words for a type name; Hebrew and Greek keep "Web" as their rows do). Where the legacy file itself is mixed, the term of the legacy labels next to the text was taken: German "Hintergrundbild" for a wallpaper in every Portal text (the Wallpaper tab, its tip and the legacy descriptions; "Hintergrundwechsel" as legacy has it), while the service texts keep "Hintergrund", the word of the legacy tray items in launcher.de.yml; the tray rule names (Service.Condition.*) are the legacy Performance row titles of each language, so Czech says "Šetřič obrazovky" as its row does, although Czech usually says "Spořič obrazovky" (a reviewer should change the row title and the tray name together).
- Texts that equal English were written with a named allowance in `same-as-english` (the review list, with the reason here): **CS, DA and DE** Portal.StatusBar.MemoryPortal ("Portal", the word in those languages; Arabic, Hebrew and Greek translate it like the Service and Renderer labels beside it); **all six** Portal.WallpaperSettingPage.SmartScreen ("WebView2 SmartScreen", a Microsoft product name); **CS** Portal.DisplayPreferences.Monitor, Property.Chip.Playing and Launcher.CustomizeMonitor (the Czech word is "Monitor"), Portal.Enum.StorageType.Bit, Portal.WallpaperSettingPage.Type.Video and Type.Web (the Czech words are Bit, Video, Web); **DA and DE** the byte units Bit, Byte, Kilobyte, Megabyte, Gigabyte, Terabyte, Petabyte, Exabyte, Yottabyte (the same words), Portal.WallpaperSettingPage.Engine.Version ("Version %{version}"), Type.Video, Type.Web, Portal.EngineInstall.Prerequisite.VcRedist ("Microsoft Visual C++ Redistributable", the product name); **DE** also Portal.StatusBar.MemoryRenderer ("Renderer", the German word) and Service.Condition.Remote ("Remote Desktop", as the legacy German text); **EL** VcRedist and Type.Web; **HE** Type.Web ("Web", as the legacy row "מנוע Web" and the other Hebrew texts write it). The 05-01 allowances (UNTRANSLATED_NAMES, legacy keeps the text) covered GIF, URL, YouTube, the engine names and the placeholder-only texts (the PausedBy and ClosedBy sentences, the keys whose English text holds only placeholders and punctuation).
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
- What the capture shows (looked at): the General page in the mirrored layout (tabs, rows, controls and the Back arrow on the right-hand side as in RTL). The text order is the known open limit (the pinned GPUI draws Arabic runs in logical order on Windows, so the words read backwards); I do not claim the Arabic is shaped or ordered correctly, and whether the translation reads well is for the review marks. No English text of the settings rows is left; English still visible is outside this plan: the window title "Sucrose Wallpaper Engine" (a product name), "Rust" and "Pre-Release" in the status bar, and the status bar quote (legacy keys Portal.Quoting0..85, whose texts are the same in every legacy language file; this plan must not change legacy texts), which was a Greek proverb in this run. Not run: a capture in HE, CS, DA, DE or EL; the translations of those five were checked by `--check` and the tests only. Not read by a person in any language.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] A locale file that is added or edited does not make cargo rebuild the Portal or the service**
- **Found during:** Task 1 (the first `cargo build` after the files existed rebuilt only the service; the Portal binary was older than the files)
- **Issue:** `rust_i18n::i18n!` embeds the locale files at compile time but tells cargo about none of them (the service's build.rs did not list them either), so adding or editing a locale file triggers no rebuild of either crate, and the i18n tests and a capture would run against the old embed (the plan's "build after the files were written" is not enough).
- **Fix:** touched `apps/sucrose-portal/src/main.rs` and `apps/sucrose/src/main.rs` (no content change) before the build and the tests; recorded the gotcha in docs/GPUI.md. The post-execution review (RP-1) removed the trap: both crates' build.rs print `cargo::rerun-if-changed=locales`.
- **Commit:** c722034a

**2. [Rule 1 - Bug] The service test "a key only English has reads in English in every language" became false**
- **Found during:** Task 1 (the forced rebuild made `cargo test -p sucrose i18n` fail: Launcher.WallCloseAll now has Arabic text)
- **Fix:** the test now asks for English where a language has no `service.<xx>.yml` and for a text of its own where the file exists, so 05-15 to 05-17 do not break it again. Renamed `a_key_reads_in_english_in_a_language_without_a_rust_only_file_and_in_its_own_text_in_one_with_it`. A stale comment in the Portal i18n tests ("English fallback until 05-14") was reworded.
- **Files modified:** apps/sucrose/src/i18n.rs, apps/sucrose-portal/src/i18n.rs
- **Commit:** 3e2fe6c7

**3. [Rule 1 - Bug] docs/FEATURES.md said the Rust-only strings stay English until 05-14..05-17**
- **Fix:** rows 88, 137 and 144 now say which six languages have their texts. **Commit:** c722034a

**Total deviations:** 3 auto-fixed. **Impact:** none on scope; since the review fix RP-1 the first one needs nothing from 05-15 to 05-17 (an added or edited locale file rebuilds both crates).

## Names later plans rely on

No name was renamed or moved. New names: the two review lists keep their paths; the service test above got a new name (nothing refers to it).

## Issues Encountered

- My helper that adds the `same-as-english` entries once wrote the section header on the same line as the last mark; `--review-mark` then failed with "line 649 is not understood". Repaired before the commit of task 2; the committed files were rewritten by `xtask`.

## Known Stubs

None. (The Arabic and Hebrew word order limit on Windows is the open GPUI limit, not a stub of this plan.)

## Threat Flags

None. T-05-28: `--check` refused placeholder and key-set differences; the texts are drawn as plain text; every key is marked for review.

## Next Phase Readiness

05-15 (ES, FR, HI, ID, IT, JA) can use the same flow. Notes for it: an added or edited locale file rebuilds the Portal and the service by itself (both build.rs print `cargo::rerun-if-changed=locales` since the review fix RP-1), so no source file needs a touch; the xtask test `the_tray_names_a_rule_with_the_title_of_its_performance_row` holds every new `Service.Condition.*` to the legacy Performance row title of its language (an exception needs a reason in its list); write `same-as-english` entries before `--review-mark` or after, but keep a newline between the last mark and the header if a script writes them; the Portal i18n tests hold, in every language with a `sucrose.<xx>.yml`, each sentence that names a Startup option or the Use button to the label the Portal draws, the Wallpaper group heading to the Wallpaper tab label, and a Rust-only key to a text of its own; keep `x` in "%{width} x %{height}" out of the translation (the sign "×" is not a letter, so no allowance is needed). UI-06 is partial in Round A (05-14 translated 6 of 24 languages) and completes in 05-18: `requirements-completed` stays empty.

## Post-execution review

Independent reviewers found the defects below after the run; each fix is its own commit (`cargo xtask localize --review-mark` run for every language whose text changed, `cargo xtask localize --check` clean after each).

- **RP-1** (also MH-3), locale rebuild gotcha documented as Portal-only and "added files only": `bd940b99`. `apps/sucrose/build.rs` and a new `apps/sucrose-portal/build.rs` print `cargo::rerun-if-changed=locales`, so an added or edited locale file rebuilds both crates (proved with `cargo build -v`: a scratch key in `sucrose.de.yml` and `service.de.yml` marked both crates Dirty and compiled them; an added scratch `service.fr.yml` rebuilt the service and `cargo test -p sucrose i18n` passed without a touch; the scratch files were removed and both crates built again), and docs/GPUI.md says so.
- **MH-2** (also RP-3), no Portal test tells a translated Rust-only text from the English fallback: `075da2c1`. A Portal i18n test asks `Portal.Connection.Lost` in its own text where `sucrose.<xx>.yml` exists and in English where it does not, and two editor test comments no longer call the German Rust-only texts the English fallback.
- **TB-1** (also TA-2), tray condition names differ from the Performance row titles: `7e9bc904`. `Service.Condition.*` takes the legacy row title of its language in CS, DA, AR, HE and EL (and DA's scope description says "fuldskærmsmodus"), with DE BatterySaver and EL FullScreen kept as named exceptions, and an xtask test compares every language with a service file against its legacy row titles.
- **TB-2**, German "Hintergrund" where the legacy labels say "Hintergrundbild": `0fcd8329`. Every German Portal text that names a wallpaper says "Hintergrundbild" (29 keys), and a Portal i18n test holds the Wallpaper group heading equal to the Wallpaper tab label.
- **MH-4**, the glossary list misses German wallpaper (and Hebrew theme): `0fcd8329` with TB-2 and the list under Accomplishments in this SUMMARY commit. The German term now follows the legacy labels and the list names it; the Hebrew part was refuted (legacy Hebrew also writes themes as bare נושא).
- **MH-1**, AR, HE and EL keep "Portal" through a same-as-english allowance: `4b4e9cb4`. The memory tooltip label is "الواجهة", "ממשק" and "Διεπαφή", and the three allowances are gone.
- **TA-3**, "C++" before Arabic or Hebrew text resolves to the sentence direction: `258aa171`. The four AR and HE texts keep "Microsoft Visual C++ Redistributable" whole after their own word for package, with no bidi control, and a Portal i18n test refuses a Latin word ending in + or # that is not followed by a Latin word in AR or HE (this is about the stored text; the known GPUI order limit is unchanged).
- **TB-4**, Czech names a label the select does not show and installs "the installer": `5bfef4a2`. DisabledByOs says "zvolte Žádné" and InstallFailed "jej nainstalujte".
- **TA-1**, quoted option labels in EL, HE and AR differ from the drawn labels: `70f57e1d`. EL quotes «Καθόλου» and «Υψηλή Προτεραιότητα», HE ״להשתמש״, AR «أولوية», and a Portal i18n test checks that each sentence naming a Startup option or the Use button holds that label.
- **TA-4**, the Web type named two ways in HE and AR: `1192de0e`. HE Type.Web is "Web" (listed under same-as-english for he) and AR OpenDevTools.Disabled says "خلفية ويب".
- **TA-5**, Hebrew stray preposition and tray verbs: `41666ced`. LoadError.Body says "וש-Sucrose", the tray items for every wallpaper lead with the legacy verbs "כבה" and "רענן", and a service i18n test holds them to the verbs of the items for one.
- **TB-5**, Danish "korrupte" on the row titled "Defekte Temaer": `3425a29f`. Delete.Description says "defekte".
- **MH-5**, the SUMMARY called the status bar quote no locale key: this SUMMARY commit. The capture note now names the legacy keys Portal.Quoting0..85.

Checks after the fixes: `cargo fmt --all -- --check` clean; `cargo clippy --workspace --all-targets -- -D warnings` exit 0; `cargo test -p xtask` 181 passed, 0 failed; `cargo test -p sucrose-portal` 576 passed, 0 failed; `cargo test -p sucrose` 932 passed, 0 failed (including the fake-backed proofs that the default settings write nothing to the Windows picture). No app was started.

**05-15 review round** (`dba8ac30`, `0f944a5f`, `e3d200fc`; see 05-15-SUMMARY.md): AR, HE, CS, DA, DE and EL got the new Rust-only keys Portal.Bin.RecycleBin and Portal.Bin.Trash (the OS's own bin name, so %{bin} is no longer English; the Czech bin sentences now say "do složky %{bin}") and the service keys Service.Engine.BuiltInGif, BuiltInVideo and AppEmbedder (the built-in engines in the fallback tooltip; CS and DE reword Service.Tooltip.Fallback so both engine slots take the nominative). Type.Video is now "Video" in AR, HE and EL and Type.Application "Application" in all six, the Latin names their legacy engine rows keep; this supersedes the native Video and Application words of the glossary list above and the TA-4 note that they keep them (Arabic Web stays "ويب"). Review marks of the six refreshed.

## Self-Check: PASSED

- The 12 locale files and both review lists exist and show `i/lf w/lf`; commits 3e2fe6c7, 3f63c79f and c722034a are ancestors of HEAD.
