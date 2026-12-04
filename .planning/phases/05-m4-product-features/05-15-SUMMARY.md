---
phase: 05-m4-product-features
plan: 15
subsystem: i18n
tags: [localization, machine-translation, rust-i18n, review-list, d-22]
requires:
  - phase: 05-m4-product-features
    provides: "05-14 flow (review marks, same-as-english allowances, tray-name test), 05-13 last Round A English keys"
provides:
  - "ES, FR, HI, ID, IT and JA texts for all 214 Portal keys and 31 service keys of the English Rust-only files"
  - "review marks (hash of each text) for those 6 languages in both translation-review.yml files"
affects: [05-16, 05-17, 05-18]
actuals:
  tokens: 92000
  tasks: 2
  commits: 3
plan_head_before: 86e59ee295f0ba30832e4f6c7efa890eeeeee773
plan_head_after: 394767d2d1fc39999febd756f4fffcb3e696f5ca
tech-stack:
  added: []
  patterns: ["hand-written Rust-only locale file per language, same key order as English", "service Condition names generated from the legacy Performance row titles, named exceptions in the xtask test"]
key-files:
  created:
    - apps/sucrose-portal/locales/sucrose.es.yml
    - apps/sucrose-portal/locales/sucrose.fr.yml
    - apps/sucrose-portal/locales/sucrose.hi.yml
    - apps/sucrose-portal/locales/sucrose.id.yml
    - apps/sucrose-portal/locales/sucrose.it.yml
    - apps/sucrose-portal/locales/sucrose.ja.yml
    - apps/sucrose/locales/service.es.yml
    - apps/sucrose/locales/service.fr.yml
    - apps/sucrose/locales/service.hi.yml
    - apps/sucrose/locales/service.id.yml
    - apps/sucrose/locales/service.it.yml
    - apps/sucrose/locales/service.ja.yml
  modified:
    - apps/sucrose-portal/translation-review.yml
    - apps/sucrose/translation-review.yml
    - xtask/src/localize.rs
    - docs/FEATURES.md
key-decisions:
  - "Every language names a monitor with the word its legacy file uses for a screen or display (ES pantalla, FR écran, IT schermo, ID layar, HI स्क्रीन, JA ディスプレイ for a numbered monitor and 画面 for a screen), so no text equals the English 'Monitor'"
  - "Sentences that name a Startup option or the Use button quote the legacy label exactly; Japanese puts the label in corner brackets so the label stays a word of its own"
requirements-completed: []
duration: 19 min
completed: 2026-12-04
status: complete
---

# Phase 5 Plan 15: Machine translations ES, FR, HI, ID, IT, JA Summary

**Machine translations of every Rust-only Portal (214) and service (31) string into Spanish, French, Hindi, Indonesian, Italian and Japanese, each key marked for review by its text hash, with `cargo xtask localize --check` clean.**

## Performance

- **Duration:** 19 min
- **Tasks:** 2
- **Files:** 12 locale files created, 2 review lists, 1 xtask test and 1 doc modified

## Accomplishments

- Per language: 214 keys in `sucrose.<xx>.yml` and 31 in `service.<xx>.yml`, the same order and placeholders as English (a script checked the placeholder set of every line before writing; `--check` checked it again). 245 keys x 6 languages = 1470 texts. Key counts per file measured with grep: 214 and 31 in each of the six.
- `cargo xtask localize --review-mark <xx>` run for all six; each has 214 marks in the Portal review list and 31 in the service one.
- `Service.Condition.*` (15 per language) are the legacy `Portal.PerformanceSettingPage.<X>` titles of the language, taken from the generated legacy file by script. Two named exceptions, both in the xtask test `the_tray_names_a_rule_with_the_title_of_its_performance_row`: **FR FullScreen** "Mode Plein Écran" (the legacy title reads "Mode Plein Ècran", a grave accent on the capital E, a typo), and **JA Graphic** "GPU 使用率" (the legacy Japanese file holds the Italian text "Utilizzo GPU" for that row; the tray uses the wording of the Processor row, "CPU 使用率"). The Portal row itself still shows the legacy text; a reviewer should fix the legacy source and the tray name together.
- Sentences that quote a label the Portal draws quote the legacy label of that language exactly: ES Ninguno, Normal, Programador, Prioridad, Usar; FR Aucun, Normal, Planificateur, Priorité, Utiliser; HI कोई नहीं, सामान्य, समय सूचीकरण, प्राथमिकता, उपयोग करें; ID Tidak Ada, Normal, Penjadwal, Prioritas, Gunakan; IT Nessuno, Normale, Schedulatore, Priorità, Usa; JA 「なし」「通常」「スケジューラ」「優先」「使用」 in corner brackets (kanji and kana are letters, so the Portal test needs a non-letter on both sides of the label). The Wallpaper group heading equals the Wallpaper tab label in each language (taken from the legacy key by script). The Light and Heavy pause texts use the legacy labels of each language (Ligero/Pesado, Léger/Lourd, हल्का/भारी, Ringan/Berat, Leggero/Pesante, 軽い/重い). The two tray items for every wallpaper lead with the verb of the legacy items for one (Cerrar/Recargar, Fermer/Recharger, Tutup/Muat Ulang, Chiudi/Ricarica; HI and JA put the verb last like the legacy items).
- Glossary: legacy files of the same language were the glossary. Terms chosen against it, with the reason: **ES** monitor is "pantalla" everywhere (legacy "Preferencias de Pantalla"; "Monitor %{number}" would equal English); **FR** the same with "écran"; **IT** "schermo" (legacy "Layout Dello Schermo"; "Monitor" equals English); **ID** "layar" (legacy "Tata Letak Layar"); **HI** "स्क्रीन" for screen and monitor, "लाइब्रेरी" for the library in the settings texts (the legacy Area, location and pagination rows use it; only the tab and sort row say "पुस्तकालय"), "इंजन" for engine (legacy "Developer.Description" uses it; the legacy engine rows say "मोटर"), "Web" as in the legacy "Web मोटर" row, and native words for Video and Application; **JA** "ディスプレイ" for a numbered monitor (legacy "ディスプレイ設定") and "画面" for a screen; **ID** "mesin" for engine (legacy "mesin WebView dan CefSharp"; the legacy engine rows say "Pemutar", player); **IT** "Scuro"/"Chiaro" for the theme mode (legacy "Tema Scura" has the wrong gender); **FR, ES, IT** the Redistributable is written with the Microsoft names of those languages ("package redistribuable", "paquete redistribuible", "pacchetto ridistribuibile") and the WebView2 Runtime as "Runtime WebView2" or "Runtime de WebView2"; **HI** "ऐप्लिकेशन" for application and "प्राथमिकता स्टार्टअप" for Priority startup; **FR, IT** the Recycle Bin placeholder follows "la" and "nel" (Corbeille, Cestino are one gender on all three systems), **ES** "la" (Papelera). "Portal" in the memory tooltip is translated as "interface" in each language (Interfaz, Interface, इंटरफ़ेस, Antarmuka, Interfaccia, インターフェース), like AR, HE and EL in 05-14.
- Restart prompt: the setting phrases are lowercase noun phrases and the body sentence is built as "To apply <setting>, the <engines> wallpapers must restart", so no verb has to agree with a singular or plural phrase in any of the six languages.
- Texts that equal English were written with a named allowance in `same-as-english` (the review list, reason here): **all six** Portal.WallpaperSettingPage.SmartScreen ("WebView2 SmartScreen", a Microsoft product name) and Type.Web ("Web", as the legacy engine rows write it; not HI/JA-native); **ES** Type.Video ("Video", as legacy), MemoryTotal ("Total"), and the byte units Bit, Byte, Kilobyte, Megabyte, Gigabyte, Terabyte, Petabyte, Exabyte, Yottabyte (the Spanish words); **FR** Engine.Version ("Version"), Arguments, Type.Application ("Application", as the legacy "Moteur Application"), MemoryTotal, MemoryService ("Service"), Property.Localization.Volume, StorageType.Bit (the French words; the other units are written as octets); **ID** SettingsPage.GroupWallpaper ("Wallpaper", the legacy tab label, which a test holds equal), Type.Video, Prerequisite.VcRedist ("Microsoft Visual C++ Redistributable", Microsoft keeps it in Indonesian), MemoryTotal, Property.Localization.Volume, the byte units Bit to Yottabyte, and Service.Condition.ScreenSaver ("Screen Saver", the legacy Indonesian title, which the tray must repeat); **IT** Type.Video, Property.Localization.Volume and the byte units Bit to Yottabyte; **HI, JA** only SmartScreen and Type.Web. Zetabyte is written "Zettabyte" (ES, ID, IT), "Zettaoctet" (FR) and in script (HI, JA), so it needs no allowance. The 05-01 allowances (names, placeholder-only texts such as PausedBy and ClosedBy, the Rule tooltip) covered GIF, URL, YouTube, the engine names and the placeholders.
- The resolution text uses the multiplication sign "×", not the letter x, so it needs no allowance (05-14 note).
- No bidirectional control character is in any file (these six languages are left to right; the writer script refuses one anyway).

## Task Commits

1. **Task 1 (tracer): ES, FR, HI** - `a5e7d121` (feat)
2. **Task 2: ID, IT, JA** - `87f39c7a` (feat)
3. **Docs** - `394767d2` (docs: FEATURES.md rows 88, 137, 144 name the twelve languages that have their texts)

**Plan metadata:** the commit of this SUMMARY, STATE.md and ROADMAP.md.

## Verification (what ran)

- `cargo xtask localize --check`: clean after task 1 (with only the 05-14 languages and ES, FR, HI present) and after task 2 (exit 0, no problem line; the one problem it found on the first run, ID Service.Condition.ScreenSaver, was fixed by the allowance above).
- `cargo test -p sucrose-portal i18n`: 24 passed. `cargo test -p sucrose i18n`: 12 passed. `cargo test -p xtask localize`: 30 passed. All run after the files were written and the crates were rebuilt (build.rs makes cargo rebuild on a locale change, 05-14 RP-1).
- `cargo fmt --all` clean. `cargo xtask ci` ran fmt and clippy -D warnings clean, then its test step failed on one known load-sensitive test (`a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once`, the 1.5 s exit bound under load); that test alone passed (1 passed), and `cargo test --workspace --no-fail-fast` then gave 3091 passed, 0 failed in 78 suites, the gate count of 05-14.
- Task 1 capture: scratch data folder `target/translate/es` (synth-library with General.Culture ES), service `--no-portal` and Portal `--no-focus GeneralSetting` from the `target/debug` binaries built after the six files were written, PrintWindow of the Portal window only, no desktop capture, no input synthesized, both processes stopped (taskkill, tasklist shows none). Log lines: `service language applied code="es"` and `language applied code="es" direction=Ltr`. `target/translate/es-general.png` is newer than `target/debug/sucrose-portal.exe`. What the capture shows (looked at): the General page with the tab names Rendimiento, Fondo de Pantalla and Otros, the rows Apariencia y Comportamiento, Idioma de la Aplicación, Tema de la Aplicación, Inicio de la Aplicación (with the new LegacyEntry sentence in Spanish), Icono en la Bandeja de Notificaciones and Fondo de Ventana, and the machine-translation note under the language row. English still visible is outside this plan: the window title "Sucrose Wallpaper Engine" (a product name), "Pre-Release" and "Rust" in the status bar and the status bar quote (legacy keys Portal.Quoting0..85, the same in every legacy language; this plan must not change legacy texts).
- Not run: a capture in FR, HI, ID, IT or JA; the translations of those were checked by `--check` and the tests only. Not read by a person in any language; no Portal run for ID, IT, JA (the plan has none). The CI Linux and macOS builds were not run (no Rust code changed except one added tuple in an xtask test list).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The tray-name test refused two legitimate tray names**
- **Found during:** Task 1 (FR) and Task 2 (JA), by reading the legacy Performance titles before writing
- **Issue:** The xtask test holds every `Service.Condition.*` to the legacy Performance row title of its language. The legacy French FullScreen title has a stray grave accent ("Plein Ècran") and the legacy Japanese Graphic title is Italian text ("Utilizzo GPU"); copying them would put a typo and a wrong-language text in the tray.
- **Fix:** two named exceptions with their reason in the test's `EXCEPTIONS` list (05-14 did the same for DE and EL). The Portal rows keep the legacy text because this plan never edits a legacy file.
- **Files modified:** xtask/src/localize.rs
- **Commits:** a5e7d121 (FR), 87f39c7a (JA)

**2. [Rule 1 - Bug] docs/FEATURES.md said the Rust-only strings stay English in 18 languages until 05-15..05-17**
- **Fix:** rows 88, 137 and 144 now name the twelve languages that have their texts and say the other 12 follow in 05-16 and 05-17. The last line of the file still has no newline.
- **Commit:** 394767d2

**Total deviations:** 2 auto-fixed. **Impact:** none on scope.

## Names later plans rely on

No name was renamed or moved. Added: two tuples in `EXCEPTIONS` of `the_tray_names_a_rule_with_the_title_of_its_performance_row` (xtask/src/localize.rs); 05-16 and 05-17 add theirs the same way if a legacy Performance title of their language is wrong.

## Issues Encountered

- First `cargo xtask localize --check` after task 2 reported ID Service.Condition.ScreenSaver as English left in; the legacy Indonesian title is "Screen Saver" and the tray must repeat it, so it was listed under `same-as-english: id:` in `apps/sucrose/translation-review.yml`.
- `cargo xtask ci` stopped on the load-sensitive WebView2 exit-bound portal test once (passed alone and in the full no-fail-fast run).

## Known Stubs

None.

## Threat Flags

None. T-05-29: `--check` refused placeholder and key-set differences; the texts are drawn as plain text; every key is marked for review.

## Next Phase Readiness

05-16 (KO, MS, NB, NL, PL, PT) and 05-17 (RO, RU, SV, TR, UK, ZH) can use the same flow. Notes: compare each language's `Service.Condition.*` with its legacy Performance titles before writing (a wrong legacy title needs a named exception in the xtask test, as FR and JA here); a language whose legacy label for a startup option or for Use is a single kanji or hanzi word needs a non-letter on both sides of the label in the sentences that name it (corner brackets, as JA here; the same holds for ZH and KO labels); the Wallpaper group heading is the legacy tab label, written by script from the legacy key; "Zetabyte" needs no allowance when written as "Zettabyte". UI-06 is partial in Round A (12 of 24 languages translated) and completes in 05-18: `requirements-completed` stays empty.

## Post-execution review

None yet (the orchestrator's reviewers read the commits after this run).

## Self-Check: PASSED

- The 12 locale files and both review lists exist and show `i/lf w/lf`; commits a5e7d121, 87f39c7a and 394767d2 are ancestors of HEAD; each locale file holds 214 (Portal) or 31 (service) keys.
