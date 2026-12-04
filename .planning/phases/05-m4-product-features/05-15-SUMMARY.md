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
  - "Every language names a monitor with the word its legacy file uses for a screen or display (ES pantalla, FR écran, IT schermo, ID layar, HI स्क्रीन, JA ディスプレイ for a numbered monitor and for a screen, the word of the legacy Display Preferences dialog; corrected by review TB-1), so no text equals the English 'Monitor'"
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
- Glossary: legacy files of the same language were the glossary. Terms chosen against it, with the reason: **ES** monitor is "pantalla" everywhere (legacy "Preferencias de Pantalla"; "Monitor %{number}" would equal English); **FR** the same with "écran"; **IT** "schermo" (legacy "Layout Dello Schermo"; "Monitor" equals English); **ID** "layar" (legacy "Tata Letak Layar"); **HI** "स्क्रीन" for screen and monitor, "लाइब्रेरी" for the library in the settings texts (the legacy Area, location and pagination rows use it; only the tab and sort row say "पुस्तकालय"), "इंजन" for engine (legacy "Developer.Description" uses it; the legacy engine rows say "मोटर"), "Web" as in the legacy "Web मोटर" row; **JA** "ディスプレイ" for a numbered monitor and for a screen (legacy "ディスプレイ設定" and "ディスプレイ間で拡張"; the first run wrote "画面" for a screen, review TB-1), "デフォルト" for a default (legacy "デフォルトに戻す") and "壊れた" for a corrupt theme (legacy row "壊れたテーマ"); **ID** "mesin" for engine (legacy "mesin WebView dan CefSharp"; the legacy engine rows say "Pemutar", player); **IT** "Scuro"/"Chiaro" for the theme mode (legacy "Tema Scura" has the wrong gender); **FR, ES, IT** the Redistributable is written with the Microsoft names of those languages ("package redistribuable", "paquete redistribuible", "pacchetto ridistribuibile") and the WebView2 Runtime as "Runtime WebView2" or "Runtime de WebView2"; **HI** "ऐप्लिकेशन" for application and "प्राथमिकता स्टार्टअप" for Priority startup; **FR, IT** the bin sentences put "la" and "nel" before %{bin}, **ES** "la": the bin is named through the Rust-only keys Portal.Bin.RecycleBin and Portal.Bin.Trash that review MH-1 added (Corbeille and Cestino on every system, Papelera de reciclaje on Windows and Papelera elsewhere), so the article agrees with the name the sentence shows; the first run chose these articles while the code still filled %{bin} with the English "Recycle Bin" or "Trash". **Wallpaper types** (review MH-2): Type.Video and Type.Application are the Latin names the legacy engine rows of each language keep ("Motor de Application", "Lecteur Video", "Pemutar Application", "Motore Application", "Video プレイヤー", "Video प्लेयर"), so the alert under a row names the type as the row title does; the first run translated them (ES, ID, IT Application, FR Video, HI and JA both) and listed only the HI words here. "Portal" in the memory tooltip is translated as "interface" in each language (Interfaz, Interface, इंटरफ़ेस, Antarmuka, Interfaccia, インターフェース), like AR, HE and EL in 05-14.
- Restart prompt: the setting phrases are lowercase noun phrases and the body sentence is built as "To apply <setting>, the <engines> wallpapers must restart", so no verb has to agree with a singular or plural phrase in any of the six languages.
- Texts that equal English were written with a named allowance in `same-as-english` (the review list, reason here): **all six** Portal.WallpaperSettingPage.SmartScreen ("WebView2 SmartScreen", a Microsoft product name) and Type.Web ("Web", as the legacy engine rows write it; not HI/JA-native), and since review MH-2 Type.Video and Type.Application (legacy type name); **ES** Type.Video ("Video", as legacy), MemoryTotal ("Total"), and the byte units Bit, Byte, Kilobyte, Megabyte, Gigabyte, Terabyte, Petabyte, Exabyte, Yottabyte (the Spanish words); **FR** Engine.Version ("Version"), Arguments, Type.Application ("Application", as the legacy "Moteur Application"), MemoryTotal, MemoryService ("Service"), Property.Localization.Volume, StorageType.Bit (the French words; the other units are written as octets); **ID** SettingsPage.GroupWallpaper ("Wallpaper", the legacy tab label, which a test holds equal), Type.Video, Prerequisite.VcRedist ("Microsoft Visual C++ Redistributable", Microsoft keeps it in Indonesian), MemoryTotal, Property.Localization.Volume, the byte units Bit to Yottabyte, and Service.Condition.ScreenSaver ("Screen Saver", the legacy Indonesian title, which the tray must repeat); **IT** Type.Video, Property.Localization.Volume and the byte units Bit to Yottabyte; **HI, JA** only the entries of all six. Zetabyte is written "Zettabyte" (ES, ID, IT), "Zettaoctet" (FR) and in script (HI, JA), so it needs no allowance. The 05-01 allowances (names, placeholder-only texts such as PausedBy and ClosedBy, the Rule tooltip) covered GIF, URL, YouTube, the engine names and the placeholders.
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

Independent reviewers found the defects below after the run; each fix is its own commit (`cargo xtask localize --review-mark` run for every language whose text changed, `cargo xtask localize --check` clean after each). Two of them also change the 05-14 languages (AR, HE, CS, DA, DE, EL); 05-14-SUMMARY.md notes what changed there.

- **MH-1** (also TA-1, RP-1), %{bin} is always filled with the English "Recycle Bin"/"Trash": `dba8ac30`. New Rust-only keys Portal.Bin.RecycleBin and Portal.Bin.Trash (in `REQUIRED_KEYS`) give the name the OS uses in each of the 12 languages, `library::bin_name` reads the key of the OS (`settings::bin_name` delegates to it), Czech says "do složky %{bin}" so the name stays in the nominative, and a Portal i18n test refuses an English bin name in the Delete row texts and both corrupt-theme toasts of every translated language. The Glossary sentence about the bin articles is corrected above.
- **RP-2**, the tray fallback tooltip puts English engine phrases into the translated sentence: `0f944a5f`. Service keys Service.Engine.BuiltInGif, BuiltInVideo and AppEmbedder are read by `engines::tray_label` when the tooltip is built (product names stay; `engines::label` keeps the English name for the log), translated in the 12 languages; CS ("Přehrává %{playing} ...") and DE ("Wiedergabe: %{playing} ...") reword Service.Tooltip.Fallback so both engine slots take the nominative, EL uses neuter names that fit its frame; a service test refuses an English engine phrase in the fallback tooltip of every language with a service file; FEATURES rows 144 and 161 say so.
- **MH-2** (also RP-3), Type.Video and Type.Application go against the legacy type names: `e3d200fc`. Both are the Latin legacy type names in all 12 languages (listed under same-as-english), and a Portal i18n test holds every Type.* label to the legacy engine row title of its type, with Arabic Web ("ويب", the word of all Arabic Rust-only texts since 05-14 TA-4) as the named exception. The glossary and same-as-english lists above are corrected.
- **TB-1**, Japanese 画面, 既定 and 破損 against the legacy ディスプレイ, デフォルト and 壊れた: `7da0f7f3`. The Display Preferences texts, PlacementFailed, the Full Screen scope texts of the Performance page and the Developer Tools screen label say ディスプレイ (the scope texts and the screen label too, so "All screens" reads the same on both pages), DeleteCopy.Body and Arguments.Reset say デフォルト, Delete.Description and both CorruptMoved toasts say 壊れた; a Portal i18n test holds the Japanese Rust-only texts to the three legacy words. The key decision about 画面 is corrected above.
- **TB-2**, Indonesian keeps "Task Manager" and calls the UAC prompt "perintah": `a28152fc`. DisabledByOs says "Pengelola Tugas" and "Aplikasi startup" (the quoted labels Tidak Ada and Normal unchanged), UacRefused and UacRefusedLeave say "izinkan permintaan Windows"; a Portal i18n test refuses the English "Task Manager" in a translated DisabledByOs.

Each language with Rust-only files now holds 216 Portal keys and 34 service keys (FEATURES row 137 updated in this SUMMARY commit); 05-16 and 05-17 translate the new keys with the rest of the English files.

Checks after the fixes: `cargo fmt --all -- --check` clean; `cargo clippy --workspace --all-targets -- -D warnings` exit 0; `cargo xtask localize --check` exit 0; `cargo test -p xtask` 181 passed, 0 failed; `cargo test -p sucrose-portal` 580 passed, 0 failed; `cargo test -p sucrose` 933 passed, 0 failed (including the fake-backed proofs that the default settings write nothing to the Windows picture). No app was started by hand.

## Self-Check: PASSED

- The 12 locale files and both review lists exist and show `i/lf w/lf`; commits a5e7d121, 87f39c7a and 394767d2 are ancestors of HEAD; each locale file holds 214 (Portal) or 31 (service) keys.
