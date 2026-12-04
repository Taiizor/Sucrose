---
phase: 05-m4-product-features
plan: 17
subsystem: i18n
tags: [localization, machine-translation, rust-i18n, review-list, d-22]
requires:
  - phase: 05-m4-product-features
    provides: "05-01 localize xtask with review marks and same-as-english, 05-06 service locale set, 05-13 last Round A English keys, 05-14..05-16 the other 18 languages and the rules their reviews added"
provides:
  - "RO, RU, SV, TR, UK and ZH texts for all 216 Portal keys and 34 service keys of the English Rust-only files"
  - "review marks (hash of each text) for those 6 languages in both translation-review.yml files; with this plan all 24 languages other than English have their Rust-only texts"
affects: [05-18]
actuals:
  tokens: 80000
  tasks: 2
  commits: 3
plan_head_before: 709daa68639a1c0cccc5316b157f994596bd34ce
plan_head_after: 18cce49a9b4ba25b752b1662439fe2af664f477e
tech-stack:
  added: []
  patterns: ["hand-written Rust-only locale file per language, same key order as English, built by a script that checks the line count, anchors and the placeholder set of every key", "tray rule names, the Wallpaper group heading and the Appearance & Behavior and Library headings copied from the legacy file by script; the Startup and Use labels inside quoted sentences are filled in from the legacy file by script"]
key-files:
  created:
    - apps/sucrose-portal/locales/sucrose.ro.yml
    - apps/sucrose-portal/locales/sucrose.ru.yml
    - apps/sucrose-portal/locales/sucrose.sv.yml
    - apps/sucrose-portal/locales/sucrose.tr.yml
    - apps/sucrose-portal/locales/sucrose.uk.yml
    - apps/sucrose-portal/locales/sucrose.zh.yml
    - apps/sucrose/locales/service.ro.yml
    - apps/sucrose/locales/service.ru.yml
    - apps/sucrose/locales/service.sv.yml
    - apps/sucrose/locales/service.tr.yml
    - apps/sucrose/locales/service.uk.yml
    - apps/sucrose/locales/service.zh.yml
  modified:
    - apps/sucrose-portal/translation-review.yml
    - apps/sucrose/translation-review.yml
    - apps/sucrose-portal/src/i18n.rs
    - docs/FEATURES.md
key-decisions:
  - "Sentences that name a Startup option or the Use button quote the legacy label of the language exactly, always inside quotation marks (Cyrillic and Chinese labels would otherwise fail the word-of-its-own test, and Turkish suffixes would attach to the label); where the Turkish verb needs a case ending, the quoted label is followed by \"seçeneğini\" (post-execution review TB-2)"
  - "Restart prompt: each setting phrase is a nominative noun phrase after a colon or a verb form that is the same in singular and plural, so no agreement is needed (RU, UK: 'Изменено: <phrase>'; RO, SV, TR 'se aplică', 'tillämpas', 'uygulanır')"
  - "Bin sentences name the bin through a quoted folder name in RU, UK and RO (folder named by %{bin}) and with 'içine' in TR, so the bin name never has to be declined"
requirements-completed: []
duration: 16 min
completed: 2026-12-04
status: complete
---

# Phase 5 Plan 17: Machine translations RO, RU, SV, TR, UK, ZH Summary

**Machine translations of every Rust-only Portal (216) and service (34) string into Romanian, Russian, Swedish, Turkish, Ukrainian and Simplified Chinese, each key marked for review by its text hash, with `cargo xtask localize --check` and `--review-check` clean; all 24 non-English languages now have their own Rust-only texts.**

## Performance

- **Duration:** 16 min
- **Started:** 2026-12-04T16:57:00Z
- **Completed:** 2026-12-04T17:14:00Z
- **Tasks:** 2
- **Files:** 12 locale files created; 2 review lists, `apps/sucrose-portal/src/i18n.rs` and `docs/FEATURES.md` modified

## Accomplishments

- Per language: 216 keys in `sucrose.<xx>.yml` and 34 keys in `service.<xx>.yml` (counted with grep: 216 and 34 in each of the six), the same order and placeholders as English. A script built the files from line lists: it refused a wrong line count, a drifted anchor (every 10 lines) and any placeholder set that differs per key; `--check` checked the placeholders again. 250 keys x 6 languages = 1500 texts.
- `cargo xtask localize --review-mark <xx>` run for all six; each has 216 marks in the Portal review list and 34 in the service one.
- Copied from the legacy file of each language by script: the 15 `Service.Condition.*` names (the Performance row titles, so the xtask tray-name test needed **no named exception** for these six languages), `Portal.SettingsPage.GroupWallpaper` (the Wallpaper tab label), `GroupBehavior` (Area.AppearanceBehavior) and `GroupLibrary` (Area.Library). The Startup labels and the Use label inside the quoted sentences are filled in from the legacy file by script: RO Niciunul, Normal, Prioritar, Planificat, Utilizează; RU Никакие, Обычные, Приоритетные, Планировщик, Использовать; SV Ingen, Normal, Prioriterad, Planerad, Använd; TR Hiçbiri, Normal, Öncelikli, Zamanlayıcı, Kullan; UK Вимкнути, Звичайний, З високим пріоритетом, За розкладом, Використовувати; ZH 无, 普通, 优先, 计划任务, 使用. The Light and Heavy pause texts use the legacy labels (Ușor/Greu, Легкий/Сильный, Lätt/Tung, Hafif/Ağır, Легкий/Важкий, 轻型/重型). The tray items for every wallpaper lead with the verb of the legacy items for one (RO Închideți/Reîncărcați, RU Закрыть/Перезагрузить, SV Stäng/Ladda Om, TR Kapat/Yenile, UK Закрити/Перезавантажити, ZH 关闭/重新加载).
- **Glossary** (legacy files were the glossary; terms chosen against them, with the reason):
  - **RO** wallpaper "tapet", screen "ecran" for a numbered monitor ("Monitor %{number}" would equal English; the legacy Expand row says "monitoarele" but the Display Preferences title says "Ecran"), engine "motor", library "bibliotecă", polite imperative "-ți" as the legacy tray items; Renderer "Randare", Portal "Interfață"; bin "Coș de reciclare" (Windows) and "Coș de gunoi" (other systems) inside "folderul „%{bin}”"; Redistributable "Pachetul redistribuibil Microsoft Visual C++", WebView2 Runtime "Runtime WebView2"; byte units in "octet" form (Octet to Yottaoctet, with the SI prefixes zetta and yotta) except Bit; the Pause hint quotes the legacy option labels „Ușor” and „Greu”, which are also adverbs; the corrupt-theme count is written label plus number ("Teme corupte mutate în folderul „…”: N") so no plural rule is needed (Romanian "20 de").
  - **RU** wallpaper "обои" (plural noun), engine "двигатель" (legacy Area.Engines "Двигатели"; the legacy rows say "Мотор для", which would read as a motor in running text), screen "экран", numbered monitor "Монитор" (legacy "На всех мониторах"); Light and Dark theme "Светлая"/"Тёмная" (legacy MenuLightTip/MenuDarkTip); Renderer "Отрисовка", Portal "Интерфейс"; the three built-in engine phrases are masculine nouns ("встроенный проигрыватель GIF", "встроенный видеоплеер", "встраиватель приложений") so the fallback tooltip "Воспроизведение через %{playing} (%{configured} недоступен)" agrees in nominative and accusative; bin "Корзина" for both keys inside "папку «%{bin}»"; Task Manager "Диспетчер задач" and "Автозагрузка приложений"; Redistributable "Распространяемый пакет Microsoft Visual C++", Runtime "Среда выполнения WebView2"; the debugging port "порт отладки" (legacy row "Порт Отладки:"); a corrupt theme is "битый" (legacy Delete row "Удаление битых тем"), in the Delete description and both toasts.
  - **SV** wallpaper "bakgrund" (legacy tab and tray items), theme "tema", screen "skärm" (legacy "Alla bildskärmar", "Skärmsläckare"; "Monitor" would equal English), engine "motor"; "kan inte användas" instead of "är inte tillgänglig" so no adjective has to agree with a product name; the System theme option is "Som systemet" ("System" would equal English), Light and Dark "Ljust" and "Mörkt" (legacy "Ljust tema"); bin "Papperskorgen" for both keys; Task Manager "Aktivitetshanteraren" and "Startappar"; "applikation" as the legacy file writes it (Applikationsspråk, Applikationstema, Applikationsinbäddare), Redistributable "Microsoft Visual C++ Redistributable-paket" and Runtime "WebView2-körmiljö" (NB did the same for the package); the Web type is "Webb", the Swedish word of the legacy row "Webbmotor", in every Rust-only text, the Open DevTools hint included; a corrupt theme is "dålig" (legacy Delete row "Radera Dåliga Teman"), in the Delete description and both toasts.
  - **TR** wallpaper "duvar kağıdı", theme "tema", library "kütüphane", engine "motor", screen "ekran" and numbered monitor "Monitör" (legacy "Tüm Monitörler"), Renderer "Oluşturucu", Portal "Arayüz", Appearance "Görünüş" (legacy "Görünüş & Davranış"); Light and Dark "Aydınlık"/"Karanlık" (legacy MenuLightTip); bin "Geri Dönüşüm Kutusu" (Windows) and "Çöp Sepeti" elsewhere, with "%{bin} içine taşındı" so no suffix attaches to the name; Task Manager "Görev Yöneticisi" and "Başlangıç uygulamaları"; Redistributable "Microsoft Visual C++ Yeniden Dağıtılabilir Paketi", Runtime "WebView2 Çalışma Zamanı"; byte units in "bayt" form; the debugging port "hata ayıklama bağlantı noktası" (legacy row "Hata Ayıklama Bağlantı Noktası:"); the pause hint says "durdurur ve hemen sürdürür" (the legacy Durdur and Sürdür option words) and quotes "Hafif" and "Ağır"; Sucrose is inflected as ending in a vowel, as the legacy Turkish texts do ("Sucrose'nin", "Sucrose'yi Aç"): Sucrose'yi, Sucrose'ye, Sucrose'nin, never Sucrose'u, Sucrose'a or Sucrose'un; a sentence that tells the user to pick a quoted option writes "“Normal” seçeneğini seçin", so no case ending follows a closing quote; the Full Screen Scope row title is "Etki Alanı" ("Etkiler" reads as "Effects"); the application embedder is "Uygulama yerleştirici" (Portal) and "uygulama yerleştirici" (tray sentence).
  - **UK** wallpaper "шпалери" (plural noun), engine "двигун" (legacy Area and rows), screen "екран", numbered monitor "Монітор"; Light and Dark theme "Світла"/"Темна"; Renderer "Візуалізація", Portal "Інтерфейс"; masculine built-in engine phrases as in Russian; bin "Кошик" (Windows) and "Смітник" (macOS) inside "папки «%{bin}»"; Task Manager "Диспетчер завдань" and "Автозавантажені програми"; Redistributable "Розповсюджуваний пакет Microsoft Visual C++", Runtime "Середовище виконання WebView2"; "Відновити налаштування за замовчуванням" quoted exactly as the legacy Restore tip.
  - **ZH** (Simplified, Mainland terms as legacy.zh.yml, D-41) wallpaper "壁纸", theme "主题", library "库" (legacy "库" and "个人库位置"), engine "引擎" (legacy Area.Engines), screen "屏幕", numbered monitor "显示器" (legacy "所有显示器"); Light theme "明亮" and Dark "深色" (legacy MenuLightTip/MenuDarkTip), in the options and in the Application Theme description; bin "回收站" and "废纸篓" (macOS); Task Manager "任务管理器" and "启动应用"; Redistributable "可再发行程序包", Runtime "运行时"; byte units 比特, 字节, 千字节 ... 尧字节; no space between Latin words and Chinese characters, as the legacy file writes them ("打开Sucrose").
- **Same-as-english allowances** (written under `same-as-english:` in `apps/sucrose-portal/translation-review.yml`, none in the service list; reasons): **all six** `Portal.WallpaperSettingPage.SmartScreen` ("WebView2 SmartScreen", a Microsoft product name) and `Type.Web`, `Type.Video`, `Type.Application` except SV Web ("Webb" is its own text): the legacy type names, as the legacy engine rows of each language keep them ("Motor Web", "Мотор для Web", "Web Motoru", "Двигун Web", "Web播放器", "Modul Video", "Плеер для Video", "Video Eklentisi", "Videospelare", "Application Motor" ...). **RO** `StorageType.Bit` and `StatusBar.MemoryTotal` ("bit" and "total" are Romanian words). **SV** `StorageType.Bit`, Byte, Kilobyte, Megabyte, Gigabyte, Terabyte, Petabyte, Exabyte, Yottabyte (the Swedish words; Zettabyte is spelt with two t, so it needs none) and `Engine.Version` ("Version %{version}"). **TR** `StorageType.Bit`. The 05-01 allowances (names, placeholder-only texts such as PausedBy and ClosedBy) covered GIF, URL, YouTube and the engine names.
- The resolution text uses the multiplication sign "×" (05-14 note). No bidirectional control character is in any file (the writer script refuses one; all six languages are left to right).
- **Portal type-name test** (`a_wallpaper_type_is_named_as_the_legacy_engine_row_of_the_type_names_it`): a new `COMPOUNDS` list names the types whose legacy row title writes the type name as part of a longer word, which the word-of-its-own check cannot accept: SV "Webbmotor" and "Videospelare", and all six types of ZH ("Gif播放器", "Web播放器", the Latin name attached to Han characters). For these the row title must still contain the type text. No new entry in `EXCEPTIONS` was needed.

## Task Commits

1. **Task 1 (tracer): RO, RU, SV** - `03592114` (feat; also the `COMPOUNDS` test change)
2. **Task 2: TR, UK, ZH** - `85c6b38f` (feat)
3. **Docs** - `18cce49a` (docs: FEATURES.md rows 88, 137 and 144 name all 24 translated languages)

**Plan metadata:** the commit of this SUMMARY, STATE.md and ROADMAP.md.

## Verification (what ran)

- `cargo xtask localize --check`: first run with ro, ru, sv listed 23 English-left keys (the allowances above); after they were added (`addSame` helper, then `--review-mark`) it was clean, and clean again for tr, uk, zh after their 13 keys were listed. `--review-check`: clean.
- `cargo test -p sucrose-portal i18n`: 32 passed (after the six files were written, rebuilt by build.rs). `cargo test -p sucrose i18n`: 13 passed.
- `cargo xtask ci` (fmt, clippy -D warnings, tests): exit 0; its log shows 78 suites, 3102 tests passed, 0 failed (the gate count after 05-16). This includes `the_tray_names_a_rule_with_the_title_of_its_performance_row` for all six languages.
- Task 1 capture: scratch data folder `target/translate/ro` (`synth-library --count 2` with `General.Culture="RO"`), service `--no-portal` and Portal `--no-focus GeneralSetting` from the `target/debug` binaries built after the files were written, PrintWindow of the Portal window only, no desktop capture, no input synthesized. Log lines: `service language applied code="ro"` and `language applied code="ro" direction=Ltr`. `target/translate/ro-general.png` (916x608) is newer than `target/debug/sucrose-portal.exe`. What it shows (looked at): the General page in Romanian: tabs General, Personal, Performanță, Tapet, Altele, the group "Aspect și Comportament", the rows Limba Aplicației (with the machine-translation note in Romanian), Tema aplicației (option "Sistem"), Pornire la Aplicație (with the classic-app sentence in Romanian), Iconiță de Notificare and Fundal Fereastră. English still visible, all outside this plan: the window title "Sucrose Wallpaper Engine" (product name), "Pre-Release" and "Rust" in the status bar, and the status bar quote (legacy keys Portal.Quoting0..85, which read the same in every legacy language; this plan must not change legacy texts). Both processes were stopped (taskkill, tasklist shows no Sucrose process afterwards).
- **Not run:** captures in RU, SV, TR, UK or ZH (their translations were checked by `--check` and the tests only); no translation was read by a native speaker, including Turkish (05-18 step TR1 has the maintainer review it); the Linux and macOS CI builds (no Rust code changed except one test list).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The Portal type-name test refuses legitimate type words in SV and ZH**
- **Found during:** Task 1 and Task 2, by reading the legacy row titles before writing
- **Issue:** The test needs the type text as a word of its own inside the legacy row title. The legacy Swedish rows write "Webbmotor" and "Videospelare", and the legacy Chinese rows "Gif播放器" ... "Application播放器"; Han characters count as letters, so no word boundary follows the Latin name.
- **Fix:** a `COMPOUNDS` list (SV Web, SV Video, six ZH types) checked with "the row title contains the type text"; the comment of the test names the reason.
- **Files modified:** apps/sucrose-portal/src/i18n.rs
- **Commit:** 03592114

**2. [Rule 1 - Bug] docs/FEATURES.md said six languages read English until 05-17**
- **Fix:** rows 88, 137 and 144 now name all 24 languages. The last line of the file still has no newline.
- **Commit:** 18cce49a

**3. [Rule 1 - Bug] Two Swedish and Turkish drafts read wrongly**
- **Found during:** a re-read before the commits
- **Fix:** SV SmartScreen.Hint "skickar varje bakgrunds adress" became "skickar adressen till varje bakgrund"; TR EngineInstall.Decline "Yükleme" (also the noun) became "Yüklemeyin" and FallbackToast.Snooze "Bir gün boyunca hatırlatma" became "Bir gün boyunca bana hatırlatma". Review marks were written after these fixes.

**Total deviations:** 3 auto-fixed. **Impact:** none on scope.

## Names later plans rely on

No name was renamed or moved. Added: the `COMPOUNDS` constant inside `a_wallpaper_type_is_named_as_the_legacy_engine_row_of_the_type_names_it` (apps/sucrose-portal/src/i18n.rs); a later round adds a tuple there if the legacy row title of a new language writes the type inside a longer word.

## Issues Encountered

- First `cargo xtask localize --check` after the RO, RU and SV files reported 23 English-left keys; each is in the allowance list above and was added under `same-as-english`, then `--check` was clean.
- The service process exited by itself when the Portal was killed after the capture (taskkill reported it not found); no process was left.

## Known Stubs

None.

## Threat Flags

None. T-05-31: `--check` refused placeholder and key-set differences; the texts are drawn as plain text; every key is marked for review.

## Next Phase Readiness

05-18 (the Round A checkpoint) can run: UI-06 is partial in Round A (24 of 24 languages have their Rust-only texts) and completes in 05-18, so `requirements-completed` stays empty. Notes for it: Turkish is machine translated and unreviewed (TR1: the maintainer reads it; the Turkish glossary above names the terms to look at: duvar kağıdı, kütüphane, monitör/ekran, "Oluşturucu" for Renderer, "Arayüz" for Portal, "Görünüş", the quoted startup labels); after the review 05-18 runs `cargo xtask localize --review-clear tr`. Russian and Ukrainian wallpaper is a plural noun ("обои", "шпалери"), which the sentences avoid in the singular verb forms where they could. The Cyrillic and Chinese Startup and Use labels sit inside quotation marks in every sentence, which the Portal word test needs.

## Post-execution review

The orchestrator's reviewers found six minor translation slips (duplicates in brackets); each fix has its own commit, re-marked the changed language with `cargo xtask localize --review-mark <xx>` (the Turkish marks stay "needs review" until 05-18 TR1) and adds a Portal i18n test that failed before it. `--check` and `--review-check` are clean; `cargo test -p sucrose-portal i18n` 38 passed, `cargo test -p sucrose i18n` 13 passed, `cargo test -p xtask` 182 passed, workspace clippy `-D warnings` and `cargo fmt --all -- --check` clean. The glossary bullets above are corrected in place.

- **TB-2** (RP-4) Turkish wording: "Etkiler" reads as "Effects", "gömücü" is an odd coinage, quoted option labels miss the accusative - `95a96cc9`: the Full Screen Scope row title is "Etki Alanı", the application embedder is "Uygulama yerleştirici" in the Portal and "uygulama yerleştirici" in the tray sentence, and the six Startup notes write "“Normal” seçeneğini seçin" so no case ending has to follow a closing quote (no other suffix after a placeholder or a quote was found in the Turkish files); test `turkish_names_a_startup_option_and_the_application_embedder_as_turkish_reads_them`.
- **TB-1** Turkish inflects the product name Sucrose differently from the maintainer's legacy Turkish - `54fff9dd`: the six consonant-final forms became the legacy vowel-final ones (Sucrose'nin, Sucrose'ye, Sucrose'yi); test `turkish_inflects_sucrose_as_the_legacy_turkish_texts_do` reads `sucrose.tr.yml` and `service.tr.yml` and accepts only the suffixes yi, ye, nin, de, den and yle.
- **TA-1** (MH-1) Romanian: four small wording slips (Pause hint labels read as adverbs, ungrammatical Snooze, misspelt SI prefixes, Task Manager name) - `da165002`: the Pause hint quotes „Ușor” and „Greu” (both are also adverbs), Snooze reads "Nu-mi mai reamintiți timp de o zi" (dative and the polite "-ți"), and the units are Zettaoctet and Yottaoctet; part (d) was not confirmed, so "Manager activități" stays; test `romanian_quotes_the_pause_options_and_asks_politely_not_to_be_reminded`.
- **RP-1** SV and RU name corrupt themes with another adjective than the legacy row title above them, and the SUMMARY glossary does not list it - `182c97e5`: the Delete description and both corrupt-theme toasts use the legacy adjective, Swedish "dåliga"/"dåligt" (legacy "Radera Dåliga Teman") and Russian "битые"/"битых"/"битая" (legacy "Удаление битых тем"), as 05-14 did for Danish and 05-15 for Japanese; test `swedish_and_russian_name_a_corrupt_theme_with_the_word_of_the_legacy_delete_row`.
- **RP-3** (TB-4) Swedish names the Web type two ways: 'Webb' as the type label, 'Web' in the DevTools hint - `a3cc43c6`: the Open DevTools hint reads "Starta först en Webb-, URL- eller YouTube-bakgrund."; test `the_dev_tools_hint_names_the_web_type_with_the_label_of_the_type` checks every language with Rust-only texts.
- **RP-2** (TB-3) ZH theme description calls the light theme 浅色 while the Light option it describes reads 明亮 - `f1813760`: the description reads "选择明亮主题、深色主题，或跟随系统设置。"; test `chinese_names_the_light_and_dark_theme_with_the_labels_the_portal_draws`.

## Self-Check: PASSED

- The 12 locale files and both review lists exist and show `i/lf w/lf`; commits 03592114, 85c6b38f and 18cce49a are ancestors of HEAD; each locale file holds 216 (Portal) or 34 (service) keys.
