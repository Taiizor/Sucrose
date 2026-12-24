---
phase: 06-m5-macos
plan: 28
subsystem: ui
tags: [i18n, translation, macos, turkish, review-marks]

requires:
  - phase: 06-20
    provides: "the English macOS texts of the Wallpaper page and the awaited-translation filter in xtask/src/localize.rs"
  - phase: 06-21
    provides: "the English macOS texts of the other pages and dialogs"
  - phase: 06-27
    provides: "the 32 texts in the first twelve languages and the reading of each English text"
provides:
  - "the 32 Round B Portal texts in ko, ms, nb, nl, pl, pt, ro, ru, sv, tr, uk, zh, each marked for review"
  - "the locale test of xtask checks every Portal, service and setup language file again (no awaited-translation filter)"
affects: [06-29, "Phase 8 (parity sign-off, translation review)"]

actuals:
  tokens: 24629
  tasks: 2
  commits: 2

commits: 2
plan_head_before: f52dc807fb9ac359af43beac32fe69ced163ac50
plan_head_after: b5b3904d3eeca811a0a7b29cbc0b6f02d93d8f38

tech-stack:
  added: []
  patterns: []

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
  - "Texts that name a macOS thing use Apple's name for it (from knowledge, not checked on a Mac); Sucrose's own words follow the language file"
  - "The Turkish review list holds only the 32 keys of this round, as in 05-120; the older Turkish texts the maintainer approved stay unmarked"
  - "No decision number was taken: docs/DECISIONS.md is unchanged"

requirements-completed: []

coverage:
  - id: D1
    description: "Each of the twelve languages has the 32 Round B keys, in English order, with the same placeholders and no bidirectional control character or carriage return"
    requirement: "MAC-04"
    verification:
      - kind: other
        ref: "plan 06-28 Task 1 and Task 2 verify commands (key, order, placeholder, mark and localize --check script)"
        status: pass
      - kind: unit
        ref: "cargo test -p sucrose-portal i18n (38 passed, with every_language_resolves_the_required_keys)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The review marks of the twelve languages are recorded after their last text edit; the Turkish section holds the 32 new keys only"
    verification:
      - kind: other
        ref: "cargo xtask localize --review-check (exit 0); Task 2 verify (tr section has 32 lines)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The awaited-translation filter is gone and no locale file of any language has a problem"
    verification:
      - kind: unit
        ref: "xtask/src/localize.rs#the_committed_locale_files_have_no_problem"
        status: pass
      - kind: other
        ref: "cargo xtask localize --check (exit 0)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The wording is correct in each language and uses the names macOS shows"
    requirement: "MAC-04"
    verification: []
    human_judgment: true
    rationale: "Machine translation that no speaker has read; the Apple terms come from memory"
  - id: D5
    description: "The new texts fit their rows, buttons and dialogs in the Portal"
    verification: []
    human_judgment: true
    rationale: "The Portal was not started in this plan"

duration: 10 min
completed: 2026-12-24
status: complete
---

# Phase 6 Plan 28: Round B texts in the other twelve languages Summary

**The 32 macOS and Linux Portal texts of Round B now read in Korean, Malay, Norwegian Bokmål, Dutch, Polish, Portuguese, Romanian, Russian, Swedish, Turkish, Ukrainian and Chinese, all marked for review, and the locale test checks all 25 languages again.**

## Performance

- **Duration:** 10 min
- **Started:** 2026-12-24T14:08:40Z
- **Completed:** 2026-12-24T14:18:57Z
- **Tasks:** 2
- **Files modified:** 14

## Accomplishments

- 384 texts added (32 keys in 12 languages); no existing line of a locale file changed.
- 192 review marks added for the first six languages, 160 for ro, ru, sv, uk and zh, and a new `tr:` section of 32.
- The test-only filter `AWAITING_TRANSLATION` with its function and test is removed.
- No `same-as-english` entry was needed.

## Task Commits

1. **Task 1: KO, MS, NB, NL, PL, PT** - `36fd4a88` (feat)
2. **Task 2: RO, RU, SV, TR, UK, ZH and the filter removal** - `b5b3904d` (feat)

## What was run

- Task 1 verify (twice: the task, then the tracer gate, which passed) and Task 2 verify (on the written texts, again after two wording edits, and again after the commit): exit 0.
- On the final tree: `cargo test -p xtask` (286 passed, 0 failed), `cargo test -p sucrose-portal i18n` (38 passed, 0 failed), `cargo xtask localize --review-check` (exit 0), `grep -rn AWAITING_TRANSLATION xtask` (nothing).
- Before the two last wording edits (yml only): `cargo fmt --all --check` (clean) and `cargo clippy --workspace --all-targets -- -D warnings` (exit 0).
- Not run: `cargo test --workspace` (the orchestrator's gate), the Portal, any Linux container or macOS check (no code outside a test module of xtask changed).
- All twelve languages were read back once from the files against the English texts (placeholders, negations, macOS names). Two edits followed: Ukrainian "set by Sucrose" uses the more usual verb, and the Turkish retry sentence no longer repeats "again".

## Turkish texts for the maintainer (EN to TR)

| # | Key (without `Portal.`) | English | Türkçe |
|---|---|---|---|
| 1 | `GeneralSettingPage.ApplicationStartup.BackgroundOff` | macOS has Sucrose turned off under Allow in the Background, so Sucrose won't start at login. Turn it on in System Settings, General, Login Items. | macOS'te Sucrose, “Arka Planda İzin Ver” altında kapalı; bu yüzden Sucrose oturum açıldığında başlamayacak. Sistem Ayarları'nda Genel, Oturum Açma Öğeleri bölümünden açın. |
| 2 | `Permission.OpenSettings` | Open System Settings | Sistem Ayarları'nı Aç |
| 3 | `GeneralSettingPage.NotifyIcon.Mac.Title` | Menu Bar Icon | Menü Çubuğu Simgesi |
| 4 | `GeneralSettingPage.NotifyIcon.Mac.Description` | Visibility in the menu bar. Sucrose will continue to run discreetly. | Menü çubuğunda görünürlük. Sucrose sessizce çalışmaya devam edecek. |
| 5 | `GeneralSettingPage.NotifyIcon.Mac.NotifyExit` | Close all Sucrose applications when the menu bar icon is closed | Menü çubuğu simgesi kapatıldığında tüm Sucrose uygulamaları da kapatılsın |
| 6 | `GeneralSettingPage.NotifyIcon.Mac.Hidden` | Open Sucrose from Applications or Launchpad to bring this window back. | Bu pencereyi geri getirmek için Sucrose'yi Uygulamalar klasöründen veya Launchpad'den açın. |
| 7 | `PerformanceSettingPage.LowPowerHint` | On macOS this follows Low Power Mode. | macOS'te bu, Düşük Güç Modu'na göre çalışır. |
| 8 | `WallpaperSettingPage.DesktopIcons.HintMac` | The icons come back when you turn this off, when Sucrose quits and when you uninstall Sucrose. Not stored: shows the current state of the desktop. | Bunu kapattığınızda, Sucrose kapandığında ve Sucrose'yi kaldırdığınızda simgeler geri gelir. Kaydedilmez: masaüstünün şu anki durumunu gösterir. |
| 9 | `WallpaperSettingPage.DesktopIcons.Confirm.HideTitle` | Hide the desktop icons? | Masaüstü simgeleri gizlensin mi? |
| 10 | `WallpaperSettingPage.DesktopIcons.Confirm.HideBody` | macOS applies this by restarting Finder. Open Finder windows close and come back in a moment. Your icons come back when you turn this off. | macOS bunu Finder'ı yeniden başlatarak uygular. Açık Finder pencereleri kapanır ve birazdan geri gelir. Bunu kapattığınızda simgeleriniz geri gelir. |
| 11 | `WallpaperSettingPage.DesktopIcons.Confirm.HideButton` | Hide Desktop Icons | Masaüstü Simgelerini Gizle |
| 12 | `WallpaperSettingPage.DesktopIcons.Confirm.HideKeep` | Keep Icons Visible | Simgeler Görünür Kalsın |
| 13 | `WallpaperSettingPage.DesktopIcons.Confirm.ShowTitle` | Show the desktop icons? | Masaüstü simgeleri gösterilsin mi? |
| 14 | `WallpaperSettingPage.DesktopIcons.Confirm.ShowBody` | macOS applies this by restarting Finder. Open Finder windows close and come back in a moment. | macOS bunu Finder'ı yeniden başlatarak uygular. Açık Finder pencereleri kapanır ve birazdan geri gelir. |
| 15 | `WallpaperSettingPage.DesktopIcons.Confirm.ShowButton` | Show Desktop Icons | Masaüstü Simgelerini Göster |
| 16 | `WallpaperSettingPage.DesktopIcons.Confirm.ShowKeep` | Keep Icons Hidden | Simgeler Gizli Kalsın |
| 17 | `WallpaperSettingPage.BackgroundImage.Aerial.Title` | Turn on Background Image? | Arkaplan Görüntüsü açılsın mı? |
| 18 | `WallpaperSettingPage.BackgroundImage.Aerial.Body` | Your current desktop picture is an Aerial or dynamic wallpaper. Sucrose can't bring it back when you turn this off, so macOS will keep showing the picture Sucrose set. You can choose your own again in System Settings, Wallpaper. | Şu anki masaüstü resminiz bir Aerial veya dinamik duvar kağıdı. Bunu kapattığınızda Sucrose onu geri getiremez; bu yüzden macOS, Sucrose'nin ayarladığı resmi göstermeye devam eder. Kendi resminizi Sistem Ayarları'nda, Duvar Kağıdı bölümünden yeniden seçebilirsiniz. |
| 19 | `WallpaperSettingPage.BackgroundImage.Aerial.TurnOn` | Turn On Background Image | Arkaplan Görüntüsünü Aç |
| 20 | `WallpaperSettingPage.BackgroundImage.Aerial.KeepOff` | Keep It Off | Kapalı Kalsın |
| 21 | `WallpaperSettingPage.BackgroundImage.LockHint` | The lock screen shows this picture too. Live playback on the lock screen isn't possible on macOS. | Kilitli ekranda da bu resim görünür. macOS'te kilitli ekranda canlı oynatma mümkün değildir. |
| 22 | `WallpaperSettingPage.BackgroundImage.PreviousUnknown` | Sucrose couldn't bring back your previous desktop picture, so macOS keeps showing this one. Choose your own again in System Settings, Wallpaper. | Sucrose önceki masaüstü resminizi geri getiremedi; bu yüzden macOS bu resmi göstermeye devam ediyor. Kendi resminizi Sistem Ayarları'nda, Duvar Kağıdı bölümünden yeniden seçin. |
| 23 | `WallpaperSettingPage.BackgroundImage.Failed.Os` | The %{os} wallpaper couldn't be changed. The setting was turned off. Turn it on again to retry. | %{os} duvar kağıdı değiştirilemedi. Ayar kapatıldı. Yeniden denemek için ayarı tekrar açın. |
| 24 | `WallpaperSettingPage.BackgroundImage.DisableSlideshow.Os` | Disable %{os} slideshow | %{os} slayt gösterisini devre dışı bırak |
| 25 | `WallpaperSettingPage.Slideshow.Os.Title` | %{os} Slideshow | %{os} Slayt Gösterisi |
| 26 | `WallpaperSettingPage.Slideshow.Os.Description` | Automatically turns off the %{os} slideshow when a live wallpaper is applied. | Canlı duvar kağıdı uygulandığında %{os} slayt gösterisini otomatik kapatır. |
| 27 | `TrayIcon.Mac.Title` | Menu Bar | Menü Çubuğu |
| 28 | `TrayIcon.Mac.Message` | Sucrose keeps running in the menu bar. Click the Sucrose icon there to continue. | Sucrose menü çubuğunda çalışmaya devam ediyor. Devam etmek için oradaki Sucrose simgesine tıklayın. |
| 29 | `TrayIcon.Mac.Close` | Close Window | Pencereyi Kapat |
| 30 | `TrayIcon.Mac.CloseCountdown` | Close Window (%{seconds}) | Pencereyi Kapat (%{seconds}) |
| 31 | `ThemeCreate.Guard.Reason.Applications` | it is the Applications folder | bu Uygulamalar klasörü |
| 32 | `ThemeCreate.Guard.Reason.System` | it is a macOS system folder | bu bir macOS sistem klasörü |

## macOS terms chosen

From knowledge of Apple's wording, not checked against a Mac. `(?)` marks the ones I am not sure of. Launchpad stays "Launchpad" except in Chinese (启动台).

| Language | System Settings | Login Items | Allow in the Background | Low Power Mode | menu bar | Finder | Applications |
|---|---|---|---|---|---|---|---|
| ko | 시스템 설정 | 로그인 항목 | 백그라운드에서 허용 | 저전력 모드 | 메뉴 막대 | Finder | 응용 프로그램 |
| ms | Seting Sistem (?) | Item Log Masuk (?) | Benarkan di Latar Belakang (?) | Mod Kuasa Rendah | bar menu (?) | Finder | Aplikasi |
| nb | Systeminnstillinger | Påloggingsobjekter | Tillat i bakgrunnen | strømsparingsmodus (?) | menylinjen | Finder | Programmer |
| nl | Systeeminstellingen | Inlogonderdelen (?) | Sta toe op de achtergrond (?) | energiebesparingsmodus (?) | menubalk | Finder | Apps (?) |
| pl | Ustawienia systemowe | Rzeczy otwierane podczas logowania | Pozwalaj w tle (?) | tryb niskiego zużycia energii (?) | pasek menu | Finder | Aplikacje (?) |
| pt | Ajustes do Sistema | Itens de Início (?) | Permitir em Segundo Plano | Modo de Pouca Energia | barra de menus | Finder | Aplicativos |
| ro | Configurări sistem | Itemuri la deschiderea sesiunii (?) | Permiteți în fundal (?) | modul consum redus (?) | bara de meniu | Finder | Aplicații |
| ru | Системные настройки | Объекты входа | Разрешить в фоновом режиме (?) | режим энергосбережения | строка меню | Finder | Программы |
| sv | Systeminställningar | Inloggningsobjekt | Tillåt i bakgrunden | strömsparläge | menyraden | Finder | Program (?) |
| tr | Sistem Ayarları | Oturum Açma Öğeleri | Arka Planda İzin Ver (?) | Düşük Güç Modu | menü çubuğu | Finder | Uygulamalar |
| uk | Системні параметри | Елементи входу | Дозволити у фоновому режимі (?) | режим енергоощадження | смуга меню | Finder | Програми |
| zh | 系统设置 | 登录项 | 允许在后台 | 低电量模式 | 菜单栏 | 访达 | 应用程序 |

Lock screen and the Wallpaper pane: ko 잠금 화면 / 배경화면, ms skrin kunci / Kertas Dinding (?), nb låst skjerm / Bakgrunnsbilde, nl toegangsscherm (?) / Achtergrond, pl ekran blokady / Tapeta, pt Tela Bloqueada / Imagem de Fundo, ro ecran de blocare / Fundal (?), ru экран блокировки / Обои, sv låsskärmen / Bakgrundsbild, tr kilitli ekran / Duvar Kağıdı, uk замкнений екран / Шпалери, zh 锁定屏幕 / 墙纸.

## Wording notes for a reviewer

- "desktop" follows each language file: pl "pulpit", uk "робочий стіл", ko "바탕 화면", pt "Área de Trabalho" (Apple's own words differ in some of them).
- Portuguese keeps the file's Brazilian "logon" on the General page.
- Dutch: the macOS texts say "inloggen" while the Windows texts beside them say "aanmelden"; the slideshow text keeps the Windows text's "live-behang".
- Korean writes "window" as "창", not Apple's "윈도우".

## Deviations from Plan

None - plan executed as written.

## Issues Encountered

None.

## Known Stubs

None.

## User Setup Required

None.

## Names later plans rely on

Removed, as the plan says: `AWAITING_TRANSLATION`, `is_awaiting_translation` and the test `an_awaited_translation_is_told_from_any_other_problem` (all in xtask/src/localize.rs). `the_committed_locale_files_have_no_problem` keeps its name. No new name.

## Next

- Not proven yet: no speaker has read the texts; the Portal was not started, so wrapping and button widths were not seen; the names macOS itself shows were not compared on a Mac. No runner line proves any of these. The macOS legs of 06-29 prove only that the locale tests pass there.
- The orchestrator shows the Turkish table above to the maintainer at the end of the round.
- 06-29 decides MAC-01 and MAC-04.

## Self-Check: PASSED

- 12 locale files, `translation-review.yml` and `xtask/src/localize.rs` present, `i/lf w/lf`.
- Commits `36fd4a88` and `b5b3904d` are ancestors of HEAD.
- `Cargo.lock` still has 977 packages.

## Post-execution correction

The orchestrator compared the macOS names of all 24 languages with Apple's Mac user guide (macOS 14 pages of Login Items, Battery and Wallpaper) after the round's last CI run. 14 languages of 06-27 and 06-28 (ar, cs, da, el, he, hi, ms, nb, pl, pt, ro, ru, sv, uk) named a pane or a switch differently and were corrected in `929f2045` and, for the Arabic Wallpaper pane, in the commit that adds this sentence; the `(?)` marks of the tables above are settled by it for those names. Turkish matches; Apple writes the pane "Duvar Kâğıdı", Sucrose keeps its own spelling "Duvar Kağıdı". The change touches locale files only; it came after CI run 51606664000 and was checked on Windows (`localize --check`, `--review-check`, the i18n tests, the workspace gate).
