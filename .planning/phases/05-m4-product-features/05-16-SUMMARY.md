---
phase: 05-m4-product-features
plan: 16
subsystem: i18n
tags: [localization, machine-translation, rust-i18n, review-list, d-22]
requires:
  - phase: 05-m4-product-features
    provides: "05-15 flow (review marks, same-as-english allowances, tray-name test), 216 Portal and 34 service English keys"
provides:
  - "KO, MS, NB, NL, PL and PT texts for all 216 Portal keys and 34 service keys of the English Rust-only files"
  - "review marks (hash of each text) for those 6 languages in both translation-review.yml files"
affects: [05-17, 05-18]
actuals:
  tokens: 90000
  tasks: 2
  commits: 3
plan_head_before: 6cf9423097b0b8630397a0220364b30c0504c064
plan_head_after: 061610fe87d19ed4c8b0cf17dc7f3e03c31bad22
tech-stack:
  added: []
  patterns: ["hand-written Rust-only locale file per language, same key order as English", "service Condition names and the Wallpaper group heading taken from the legacy file by script"]
key-files:
  created:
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
  modified:
    - apps/sucrose-portal/translation-review.yml
    - apps/sucrose/translation-review.yml
    - apps/sucrose-portal/src/i18n.rs
    - docs/FEATURES.md
key-decisions:
  - "Every language names a monitor with its legacy word for a screen (MS skrin, NB skjerm, NL scherm, PL ekran, PT tela; KO keeps 모니터 for a numbered monitor and 화면 for a screen as the legacy rows do), so no text equals the English 'Monitor'"
  - "Sentences that name a Startup option or the Use button quote the legacy label exactly; Korean puts the labels in curly quotes so the label is a word of its own"
  - "Polish names the bin as 'folderu Kosz' and counts with 'liczba: N' to avoid declining the bin name and the numeral; Czech did the same for the bin in 05-15"
requirements-completed: []
duration: 24 min
completed: 2026-12-04
status: complete
---

# Phase 5 Plan 16: Machine translations KO, MS, NB, NL, PL, PT Summary

**Machine translations of every Rust-only Portal (216) and service (34) string into Korean, Malay, Norwegian Bokmål, Dutch, Polish and Portuguese, each key marked for review by its text hash, with `cargo xtask localize --check` clean.**

## Performance

- **Duration:** 24 min
- **Tasks:** 2
- **Files:** 12 locale files created, 2 review lists, 1 Portal test (exception list) and 1 doc modified

## Accomplishments

- Per language: 216 keys in `sucrose.<xx>.yml` and 34 in `service.<xx>.yml`, the same order and placeholders as English. A script wrote the files from line lists and refused a line count that differs from English and any placeholder set that differs per key; `--check` checked the placeholders again. Counted with grep: 216 and 34 in each of the six. 250 keys x 6 languages = 1500 texts.
- `cargo xtask localize --review-mark <xx>` run for all six; each has 216 marks in the Portal review list and 34 in the service one.
- `Service.Condition.*` (15 per language) and `Portal.SettingsPage.GroupWallpaper`, `GroupBehavior`, `GroupLibrary` are copied from the legacy file of the language by script (the Performance row titles, the Wallpaper tab label, the Area headings). No named exception was needed in the xtask tray-name test. The legacy Malay file has two odd row titles the tray repeats on purpose so tray and row agree: FullScreen "Mod Pantas Layar Penuh" ("pantas" means fast) and Virtualization "Penyambungan" (connection); a reviewer should fix the legacy source and the tray name together.
- Sentences that quote a label the Portal draws quote the legacy label of that language exactly: KO “없음”, “일반”, “우선 순위”, “스케줄러”, “사용”; MS Tidak Ada, Normal, Penjadwal, Prioritas, Guna (the legacy Use label is "Guna", not "Gunakan"; the Portal test caught the first guess); NB Ingen, Normal, Planlegger, Prioritet, Bruk; PL Brak, Normalne, Harmonogram, Priorytet, Użyj; PT Nenhum, Normal, Agendador, Prioridade, Usar. NL Geen, Normaal, Planner, Prioriteit, Gebruiken. Light and Heavy in the pause hint use the legacy labels (가벼운/무거운, Ringan/Berat, Lett/Tung, Licht/Zwaar, Lekki/Ciężki, Leve/Pesado). The two tray items for every wallpaper keep the verb of the legacy items for one (KO and NL put the verb last like the legacy items).
- **Glossary** (legacy files were the glossary; terms chosen against them, with the reason):
  - **KO** wallpaper "배경화면" (tab and tray, the legacy rows also write "배경 화면" in places); screen "화면", numbered monitor "모니터" (legacy "모든 모니터"); engine "엔진"; theme mode texts "밝은/어두운 테마" (legacy MenuLightTip/MenuDarkTip); the Pause rule's hint says "일시 정지" and "재개", the legacy Pause and Resume option words of the same page ("다시 시작" is the restart of the restart prompt); Redistributable "재배포 가능 패키지"; bin "휴지통" on every system; "기존 Sucrose 앱" for the classic app.
  - **MS** wallpaper "wallpaper" in sentences (the legacy descriptions and tray items write "wallpaper"; the tab label "Kertas Dinding" is only the group heading, which a test holds equal to the tab); library "perpustakaan" (legacy Area and Library Location row; the tab says "Pustaka"); engine "enjin" (legacy Area.Engines; the rows say "Pemain"); light theme "terang" (the Light option and legacy MenuLightTip "Tema Terang"); the debugging port "port debugging" (legacy row label "Port Debugging:"); screen "skrin" ("Monitor %{number}" would equal English); bin "Tong Kitar Semula" (Windows) and "Tong Sampah" elsewhere; WebView2 Runtime written "Runtime WebView2" and the Redistributable "Pakej Microsoft Visual C++ Redistributable" so neither equals English.
  - **NB** wallpaper "bakgrunnsbilde" in the Portal (legacy descriptions; the tab "Bakgrunn" is only the group heading), "bakgrunn" in the service texts (the word of the legacy tray items in launcher.nb.yml, which the items for every wallpaper replace with more than one monitor; the German service texts keep "Hintergrund" the same way); screen "skjerm"; engine "motor"; the Runtime "WebView2-kjøretid", the Redistributable "Microsoft Visual C++ Redistributable-pakke"; bin "Papirkurv" for both keys; Task Manager "Oppgavebehandling" and "Oppstartsapper".
  - **NL** wallpaper "achtergrond" (tab and tray); theme plural "thema's" (the legacy "Themata" is not standard Dutch); screen "scherm"; Status bar Service is "Dienst", Renderer "Weergaveproces" (both would be English or a loanword otherwise), and the connection error names the "achtergronddienst" with the same word; the debugging port is "debugging-poort" (legacy row label "Debugging-Poort:"); bin "Prullenbak" (Windows) and "Prullenmand" (macOS word) so "de %{bin}" agrees; Task Manager "Taakbeheer" and "Opstart-apps"; the Application type word is "Toepassing" (see the test exception below).
  - **PL** wallpaper "tapeta" (tab and tray); theme "motyw" (legacy writes both "Tematy" in the Delete row and "motywów" in the library tip; the tip's word is used); screen "ekran"; engine "silnik"; bin "Kosz" for both keys, named through "do folderu %{bin}" because a PL bin name cannot be declined; the Renderer label is "Moduł renderujący", the word of the service texts ("silnik" is the engine); the Redistributable "pakiet Microsoft Visual C++ Redistributable"; Task Manager "Menedżer zadań" and "Aplikacje startowe".
  - **PT** (Brazilian, as the legacy file) wallpaper "papel de parede", screen "tela" (legacy "telas"; "Monitor" would equal English), engine "motor"; bin "Lixeira" for both keys (the macOS word is "Lixo"; one feminine name keeps "para a %{bin}" correct); Task Manager "Gerenciador de Tarefas" and "Aplicativos de inicialização"; the Redistributable "Pacote Redistribuível do Microsoft Visual C++" and the Runtime "Runtime do WebView2"; the Video type is "Vídeo" with its accent; the Delete Copy and Delete File dialogs say "Eliminar", the verb of the legacy tooltips of the buttons that open them (the legacy "Excluir" is the plain Delete of a library card).
- **Same-as-english allowances** (written under `same-as-english:` in `apps/sucrose-portal/translation-review.yml`, no service entry was needed; reasons): **all six** `Portal.WallpaperSettingPage.SmartScreen` ("WebView2 SmartScreen", a Microsoft product name). `Type.Web` and, except where noted, `Type.Video` and `Type.Application`: the legacy type name, as the legacy engine rows of the language keep it (KO, MS, NB: all three; NL: Web and Video, its Application is "Toepassing"; PL: all three; PT: Web and Application, its Video is "Vídeo"). **MS, PL** `StorageType.Bit` ("bit" is their word). **NB, NL** the byte units Bit, Byte, Kilobyte, Megabyte, Gigabyte, Terabyte, Petabyte, Exabyte, Yottabyte are the same words (Zettabyte is spelt with two t, so it needs none). **PT** the same units except Kilobyte ("Quilobyte"). **NL** `Property.Localization.Volume` ("Volume" is the Dutch word) and `Portal.RestartPrompt.Later` ("Later" is the Dutch word). **PT** `Property.Localization.Volume` and `Portal.StatusBar.MemoryTotal` ("Volume" and "Total" are the Portuguese words). Zero entries in the service list.
- The resolution text uses the multiplication sign "×" (05-14 note). No bidirectional control character is in any file (all six languages are left to right; the writer refused one).
- Restart prompt: each setting phrase is a lowercase noun phrase and the sentence ends with it after a colon, so no verb has to agree with it (KO, MS, NB, NL, PT; PL follows the same shape).

## Task Commits

1. **Task 1 (tracer): KO, MS, NB** - `5b86f1dd` (feat)
2. **Task 2: NL, PL, PT** - `5c81cf55` (feat)
3. **Docs** - `061610fe` (docs: FEATURES rows 88, 137, 144 name the eighteen languages that have their texts)

**Plan metadata:** the commit of this SUMMARY, STATE.md and ROADMAP.md.

## Verification (what ran)

- `cargo xtask localize --check`: exit 0, no problem line, after task 1 (KO, MS, NB and the 05-14/05-15 languages present) and after task 2 (all 18).
- `cargo test -p sucrose-portal i18n`: 28 passed; `cargo test -p sucrose i18n`: 12 passed. Both ran after the files were written and the crates rebuilt (build.rs rebuilds on a locale change).
- `cargo xtask ci`: fmt and clippy -D warnings clean; its test step stopped on two known load-sensitive WebView2 tests in `apps/sucrose/tests/portal.rs` (`a_webview2_renderer_closed_right_after_its_start_on_a_new_profile_exits_at_once`, `switching_web_themes_on_webview2_closes_each_renderer_cleanly`, the 1.5 s exit bound under a parallel build); each passed alone (1 passed). `cargo test --workspace --no-fail-fast` then gave 3096 passed, 0 failed in 78 suites, the gate count after 05-15.
- Task 1 capture: scratch data folder `target/translate/ko` (synth-library with `General.Culture="KO"`), service `--no-portal` and Portal `--no-focus GeneralSetting` from the `target/debug` binaries built after the KO, MS and NB files were written, PrintWindow of the Portal window only, no desktop capture, no input synthesized, both processes stopped with taskkill (tasklist shows no Sucrose process). Log lines: `service language applied code="ko"` and `language applied code="ko" direction=Ltr`. `target/translate/ko-general.png` (916x608) is newer than `target/debug/sucrose-portal.exe`. What the capture shows (looked at): the General page in Korean: tabs 일반, 개인, 성능, 배경화면, 기타; the group "외관 및 동작", rows 애플리케이션 언어 (with the machine-translation note in Korean), 애플리케이션 테마, 시작 시 실행 (with the new classic-app sentence in Korean), 알림 아이콘, 창 배경. English still visible, all outside this plan: the window title "Sucrose Wallpaper Engine" (product name), "Pre-Release" and "Rust" in the status bar and the Italian status bar quote (legacy keys Portal.Quoting0..85, same in every language); the legacy startup row text still says "벽지" for wallpaper (a legacy text this plan must not change).
- Not run: captures in MS, NB, NL, PL, PT (checked by `--check` and the tests only); no translation was read by a native speaker; Linux and macOS CI builds (no Rust code changed except the test exception list).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The Portal type-name test refuses two legitimate type words**
- **Found during:** Task 1 (MS) and while reading the legacy rows for NL and PT
- **Issue:** `a_wallpaper_type_is_named_as_the_legacy_engine_row_of_the_type_names_it` needs the lowercase type word inside the legacy row title. The legacy Malay row is "Pemain Urll" (a typo), the legacy Dutch row the one word "Toepassingsmotor".
- **Fix:** two named exceptions with their reasons next to the existing Arabic one: `("ms", "Url")`, `("nl", "Application")`. The Malay type text is "URL", the Dutch "Toepassing". (A third exception, `("pt", "Video")`, was added before the Portuguese file existed; the Portuguese type "Vídeo" and the legacy row "Reprodutor de Vídeo" write the same precomposed í, so the check passes, and the review fix MH-1 removed it.)
- **Files modified:** apps/sucrose-portal/src/i18n.rs
- **Commit:** 5b86f1dd

**2. [Rule 1 - Bug] Malay "Gunakan" instead of the legacy Use label "Guna"**
- **Found during:** Task 1, by `cargo test -p sucrose-portal i18n` (the label test)
- **Fix:** `Portal.DisplayPreferences.PerDisplay.Description` says "Guna", review mark refreshed before the commit.
- **Commit:** 5b86f1dd

**3. [Rule 1 - Bug] docs/FEATURES.md rows 88, 137 and 144 said 12 languages still read English**
- **Fix:** the rows name KO, MS, NB, NL, PL and PT and say the other 6 follow in 05-17; the last line of the file still has no newline.
- **Commit:** 061610fe

**Total deviations:** 3 auto-fixed. **Impact:** none on scope.

## Names later plans rely on

No name was renamed or moved. Added: two tuples in `EXCEPTIONS` of `a_wallpaper_type_is_named_as_the_legacy_engine_row_of_the_type_names_it` (apps/sucrose-portal/src/i18n.rs); 05-17 adds its own the same way if a legacy row title of RO, RU, SV, TR, UK or ZH cannot hold its type word.

## Issues Encountered

- First `localize --check` after the KO, MS and NB files reported 22 English-left keys; each is in the allowance list above (the check output was parsed and the keys appended to `same-as-english`, then `--check` was clean).
- `cargo xtask ci` stopped on the two known WebView2 exit-bound tests once (passed alone and in the full no-fail-fast run).
- An untracked `design/` folder appeared in the working tree during the run; it is not part of this plan and was left alone.

## Known Stubs

None.

## Threat Flags

None. T-05-30: `--check` refused placeholder and key-set differences; the texts are drawn as plain text; every key is marked for review.

## Next Phase Readiness

05-17 (RO, RU, SV, TR, UK, ZH) can use the same flow. Notes: copy the Service.Condition names, the Wallpaper group heading and the Appearance & Behavior and Library headings from the legacy file by script; check each language's Use label and Startup labels against the legacy file before writing (the first MS guess was wrong); a language whose legacy type rows cannot hold the type word needs a named exception in the Portal type-name test; a language with Cyrillic, Chinese or other letters that attach particles to a label needs quotes (as KO here) around the Startup and Use labels; "Monitor %{number}" must use the legacy word for a screen where the language keeps "Monitor" as the English word. UI-06 is partial in Round A (18 of 24 languages translated) and completes in 05-18: `requirements-completed` stays empty.

## Post-execution review

Independent reviewers found the defects below after the run; each fix is its own commit (`cargo xtask localize --review-mark` run for the language whose text changed, `cargo xtask localize --check` clean after each). No legacy or launcher file was changed. The glossary list and deviation 1 above are corrected in place.

- **MH-1** (also RP-1, TB-2, TA-1), the Portuguese exception in the type-name test is not needed and its stated reason is false: `d336e958`. `("pt", "Video")` and its comment sentence are removed from `EXCEPTIONS`, so the Portuguese Type.Video is checked against the legacy row "Reprodutor de Vídeo" again; the Malay and Dutch exceptions stay.
- **TA-2**, the Norwegian service wallpaper noun differs from the legacy tray items: `2707f4e6`. The items for every wallpaper ("Lukk alle bakgrunner", "Last inn alle bakgrunner på nytt"), the no-wallpaper tooltips and the reasons say "bakgrunn" like the legacy tray items in launcher.nb.yml, and a service i18n test refuses "bakgrunnsbild" in the Norwegian service texts; the Portal PerDisplay text stays (the legacy Portal file writes "bakgrunn" too).
- **TA-3**, the Portuguese delete dialogs use another verb than the buttons that open them: `b8050678`. Property.DeleteCopy.Title/Confirm say "Eliminar Cópia" and Property.FileDelete.Title/Confirm "Eliminar este arquivo"/"Eliminar Arquivo", the verb of the legacy tooltips, and a Portal i18n test holds both Portuguese titles to their tooltips.
- **TA-4**, Polish translates "Renderer" two ways, one with the engine word: `835e261d`. Portal.StatusBar.MemoryRenderer says "Moduł renderujący" as the service texts do, and an xtask localize test reads both Polish files and refuses "silnik" in the renderer label.
- **TA-5**, Dutch names the service and the debugging port with different terms: `fbaf13dd`. Portal.Connection.Failed says "achtergronddienst" (the status bar's "Dienst") and the restart prompt "de debugging-poort" (the legacy row label), and a Portal i18n test holds both Dutch texts to those words.
- **TB-1**, the Korean pause hint says restart for resume, and the counter note can read as "not all": `f45a007b`. Pause.Hint says "일시 정지했다가 즉시 재개합니다" and "재개하는 데" (the legacy Pause and Resume option words), CounterHint says "하나도 작동하지 않습니다", and a Portal i18n test refuses "다시 시작" in the hint and "모두" in the note.
- **TB-3**, Malay names the light theme and the debugging port with other words than the labels the Portal draws: `61876de8`. ThemeMode.Description says "tema terang" (the Light option) and the restart prompt "port debugging" (the legacy row label "Port Debugging:"), and a Portal i18n test holds both Malay texts to those labels.

Checks after the fixes: `cargo fmt --all -- --check` clean; `cargo clippy --workspace --all-targets -- -D warnings` exit 0; `cargo xtask localize --check` and `--review-check` exit 0; `cargo test -p sucrose-portal` 584 passed, 0 failed (`i18n` filter: 32 passed); `cargo test -p sucrose --bins` 879 passed, 0 failed (`i18n` filter: 13 passed); `cargo test -p xtask` 182 passed, 0 failed. No app was started.

## Self-Check: PASSED

- The 12 locale files and both review lists exist and show `i/lf w/lf`; commits 5b86f1dd, 5c81cf55 and 061610fe are ancestors of HEAD; each locale file holds 216 (Portal) or 34 (service) keys.
