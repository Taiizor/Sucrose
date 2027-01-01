---
phase: 06-m5-macos
plan: 74
subsystem: ui
tags: [i18n, translation, macos, tcc, permissions, turkish, review-marks]

requires:
  - phase: 06-m5-macos
    provides: "The English Round D texts of 06-58, 06-62, 06-69 and 06-71, the Round D texts of the first twelve languages (06-73), 06-72's sentences of macOS's own questions and 06-72's copies of Apple's Files and Folders page"
provides:
  - "The fourteen new Portal texts of Round D and the corrected VP9 note in ko, ms, nb, nl, pl, pt, ro, ru, sv, tr, uk, zh, each marked for review"
  - "The Portal's texts of Round D now exist in all 25 languages"
  - "The locale test of xtask checks every language file again (no list of awaited translations)"
affects: [06-75, "Phase 8 (parity sign-off, translation review)"]

actuals:
  # chars/4 over the diff of the two task commits only; the files read and the output are not counted.
  tokens: 30000
  tasks: 2
  commits: 2

plan_head_before: f6aef56d5d36e575be05a796a3c564bdb19eb3a7
plan_head_after: db5c81d898fb384d0784ad4280d37ba66876272c
commits: 2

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
  - "System Audio Recording Only stays English inside the language's quotation marks: none of the Apple pages read names that list, in any language"
  - "The Turkish Input Monitoring note writes Sucrose'nin where macOS's question writes Sucrose'un: the Portal's tests require the legacy inflection in Portal texts"
  - "The Turkish review list holds only the 14 keys of this round; the older Turkish texts the maintainer approved stay unmarked"

requirements-completed: []

coverage:
  - id: D1
    description: "Twelve languages have the fourteen new Round D keys and the corrected VP9 note, in the order of the English file, without bidirectional control characters or carriage returns, each marked for review; the Turkish note is the one of D-63"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "the verify commands of 06-74 Task 1 and Task 2 (exit 0, 'ok 13 keys and the note in 6 languages, besides: Portal.Permission.Reopen')"
        status: pass
      - kind: unit
        ref: "cargo test -p sucrose-portal (1015 passed); cargo xtask localize --check (exit 0); cargo xtask localize --review-check (exit 0)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The list of awaited translations is gone and no locale file of any language has a problem"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "xtask/src/localize.rs#the_committed_locale_files_have_no_problem"
        status: pass
    human_judgment: false
  - id: D3
    description: "The names of macOS's switches and lists are the ones Apple's guide of each language uses, except System Audio Recording Only, which no page names"
    requirement: MAC-03
    verification: []
    human_judgment: true
    rationale: "Read from Apple's public pages (tables below) and found there by a script, not compared with System Settings on a Mac"
  - id: D4
    description: "The wording is correct in each language and fits its notes, buttons and toast"
    requirement: MAC-03
    verification: []
    human_judgment: true
    rationale: "Machine translation that no speaker has read (backstop truth of the plan); the Portal was not started. The maintainer reads the Turkish texts"

duration: "about 1h 45min, most of it waiting for Apple's pages"
completed: 2027-01-01
status: complete
---

# Phase 6 Plan 74: Round D texts in the last twelve languages Summary

**The Portal's Round D notes about macOS permissions, the two performance hints and the corrected VP9 note now read in the last twelve languages, and the locale test checks all 25 again. All new texts are marked for review. No speaker has read them and the Portal was not started.**

## Performance

- **Duration:** about 1 h 45 min (the site limits how fast its pages can be read)
- **Completed:** 2027-01-01T19:46Z (last check)
- **Tasks:** 2 of 2
- **Files modified:** 14

## Accomplishments

- 180 texts: fourteen new keys (the thirteen of the plan and `Portal.Permission.Reopen`) and the rewritten `CodecBuiltIn` note, in ko, ms, nb, nl, pl, pt, ro, ru, sv, tr, uk, zh.
- `cargo xtask localize --check` exits 0. The test-only list of awaited keys, its helper, the helper's test and the filter are gone, so the next new key without its translations fails the locale test.
- The last sentence of the Input Monitoring note is the one of `xtask/locales/infoplist.yml` in eleven languages. Turkish differs by one suffix (see Deviations).

## Task Commits

1. **Task 1: KO, MS, NB, NL, PL, PT (tracer)** - `dc9fed5f` (feat). The tracer gate ran Task 1's verify command again after the commit: exit 0.
2. **Task 2: RO, RU, SV, TR, UK, ZH and the filter** - `db5c81d8` (feat).

## Apple's names, per language

Pages are `https://support.apple.com/<locale>/guide/mac-help/<page>/mac`, read on 2027-01-01. Nothing of the project was in a request.

| Name | Page |
|---|---|
| Input Monitoring | `mchl4cedafb6` |
| Local Network | `mchla4f49138` |
| Accessibility | `mh43185` |
| Files and Folders | `mchld5a35146` (the copies 06-72 fetched the same day) |
| Click wallpaper to reveal desktop, Only in Stage Manager | `mchlp1119/15.0` (the macOS 15 version) |
| Screen Sharing | `mh11848` |
| System Audio Recording Only | `mchld6aa7d23` (does not name it in any of the twelve) |
| System Settings | every page above |

| Language (locale) | System Settings | Input Monitoring | Accessibility | Local Network | Files and Folders |
|---|---|---|---|---|---|
| ko (ko-kr) | 시스템 설정 | 입력 모니터링 | 손쉬운 사용 | 로컬 네트워크 | 파일 및 폴더 |
| ms (ms-my) | Seting Sistem | Pemantauan Input | Kebolehcapaian | Rangkaian Setempat | Fail & Folder |
| nb (no-no) | Systeminnstillinger | Inndataovervåkning | Tilgjengelighet | Lokalt nettverk | Filer og mapper |
| nl (nl-nl) | Systeeminstellingen | Invoer vastleggen | Toegankelijkheid | Lokaal netwerk | Bestanden en mappen |
| pl (pl-pl) | Ustawienia systemowe | Monitorowanie wprowadzania | Dostępność | Sieć lokalna | Pliki i foldery |
| pt (pt-br) | Ajustes do Sistema | Monitoração de Entrada | Acessibilidade | Rede Local | Arquivos e Pastas |
| ro (ro-ro) | Configurări sistem | Monitorizare intrare | Accesibilitate | Rețea locală | Fișiere și dosare |
| ru (ru-ru) | Системные настройки | Мониторинг ввода | Универсальный доступ | Локальная сеть | Файлы и папки |
| sv (sv-se) | Systeminställningar | Övervakning av inmatning | Hjälpmedel | Lokalt nätverk | Filer och mappar |
| tr (tr-tr) | Sistem Ayarları | Giriş İzleme | Erişilebilirlik | Yerel Ağ | Dosyalar ve Klasörler |
| uk (uk-ua) | Системні параметри | Контроль входу | Доступність | Локальна мережа | Файли та папки |
| zh (zh-cn) | 系统设置 | 输入监控 | 无障碍 | 本地网络 | 文件和文件夹 |

| Language | Click wallpaper to reveal desktop | Only in Stage Manager | Screen Sharing |
|---|---|---|---|
| ko | 배경화면을 클릭하여 데스크탑 표시 | 스테이지 매니저에서만 | 화면 공유 |
| ms | Klik hias latar untuk mendedahkan desktop | Hanya dalam Stage Manager | Perkongsian Skrin |
| nb | Klikk på bakgrunnen for å vise skrivebordet | Kun i Stage Manager | Skjermdeling |
| nl | Klik op achtergrond om bureaublad te tonen | Alleen in Stage Manager | Schermdeling |
| pl | Kliknij w tapetę, aby odsłonić biurko | Tylko w widoku Stage Manager | Udostępnianie ekranu |
| pt | Clique na imagem de fundo para revelar a mesa | Apenas no Organizador Visual | Compartilhamento de Tela |
| ro | Efectuarea unui clic pe fundal afișează desktopul | Doar în Manager de scenă | Partajare ecran |
| ru | Показать Рабочий стол при нажатии на обоях | Только в Постановщике | Общий экран |
| sv | Klicka på bakgrundsbilden för att visa skrivbordet | Enbart i Blickfång | Skärmdelning |
| tr | Masaüstünü göstermek için duvar kâğıdını tıklayın | Yalnızca Sahne Yöneticisi'nde | Ekran Paylaşma |
| uk | Показувати робочий стіл після клацання на шпалері | Тільки у Постановнику | Спільний екран |
| zh | 点按墙纸以显示桌面 | 仅在台前调度中 | 屏幕共享 |

Apostrophes are written as each language file has them (straight in Turkish), not as Apple's page has them.

## Turkish texts for the maintainer

Formal "siz". The note under the built-in player is the text of D-63 word for word.

| Key (`Portal.` left out) | English | Turkish |
|---|---|---|
| `Permission.SystemAudio.Denied` | Sucrose can't hear your Mac's sound, so audio-reactive wallpapers stay silent. Turn on Sucrose under System Audio Recording Only in System Settings. | Sucrose, Mac'inizin sesini duyamıyor; bu yüzden sese tepki veren duvar kağıtları sesle birlikte hareket etmiyor. Sistem Ayarları'nda “System Audio Recording Only” bölümünden Sucrose'yi açın. |
| `Permission.Reopen` | If it stays silent, quit and open Sucrose again. | Duvar kağıdı hâlâ tepki vermiyorsa Sucrose'den çıkıp yeniden açın. |
| `Permission.InputMonitoring.Info` | macOS asks for Input Monitoring the first time, so Sucrose can pass key presses to the wallpaper. Sucrose itself doesn't store or send what you type. | Sucrose tuş basışlarınızı duvar kağıdına iletebilsin diye macOS ilk seferde “Giriş İzleme” izni ister. Sucrose'nin kendisi yazdıklarınızı saklamaz ve göndermez. |
| `Permission.InputMonitoring.Denied` | Keyboard forwarding needs Input Monitoring, and macOS hasn't allowed it. Turn on Sucrose under Input Monitoring in System Settings. If keys still don't reach the wallpaper, quit and open Sucrose again. | Tuş basışlarının duvar kağıdına iletilmesi için “Giriş İzleme” izni gerekir, ancak macOS bu izni vermedi. Sistem Ayarları'nda “Giriş İzleme” bölümünden Sucrose'yi açın. Tuş basışları yine de duvar kağıdına ulaşmıyorsa Sucrose'den çıkıp yeniden açın. |
| `Permission.Accessibility.Info` | Without Accessibility, Sucrose counts the desktop as focused when Finder is in front and none of its windows has focus. That is a close guess, not an exact one. | “Erişilebilirlik” izni olmadan Sucrose, Finder öndeyken ve Finder pencerelerinden hiçbiri odakta değilken masaüstünü odaklanmış sayar. Bu kesin bir sonuç değil, gerçeğe yakın bir tahmindir. |
| `Permission.Accessibility.Grant` | Grant Accessibility for precise detection | Hassas algılama için “Erişilebilirlik” izni verin |
| `Permission.Accessibility.On` | Precise detection is on. | Hassas algılama açık. |
| `Permission.RevealDesktop.Info` | Your Mac is set to reveal the desktop when you click the wallpaper. A click on an interactive wallpaper also moves your windows aside. To stop that, set Click wallpaper to reveal desktop to Only in Stage Manager. | Mac'iniz, duvar kağıdını tıkladığınızda masaüstünü gösterecek şekilde ayarlanmış. Bu yüzden etkileşimli bir duvar kağıdını tıkladığınızda pencereleriniz de kenara çekilir. Bunu önlemek için “Masaüstünü göstermek için duvar kâğıdını tıklayın” ayarında “Yalnızca Sahne Yöneticisi'nde” seçeneğini seçin. |
| `Permission.LocalNetwork.Denied` | macOS blocked Sucrose from reaching your local network, so this wallpaper may not load. Turn on Sucrose under Local Network in System Settings. | macOS, Sucrose'nin yerel ağınıza erişmesini engelledi; bu yüzden bu duvar kağıdı yüklenmeyebilir. Sistem Ayarları'nda “Yerel Ağ” bölümünden Sucrose'yi açın. |
| `Permission.Folders.Denied` | macOS didn't let Sucrose open this folder. Turn on Sucrose under Files and Folders in System Settings, or choose a folder inside Sucrose's own data folder. | macOS, Sucrose'nin bu klasörü açmasına izin vermedi. Sistem Ayarları'nda “Dosyalar ve Klasörler” bölümünden Sucrose'yi açın veya Sucrose'nin kendi veri klasöründeki bir klasörü seçin. |
| `Permission.Folders.MoveDenied` | macOS didn't let Sucrose use that folder. Allow it in System Settings, or choose another folder. | macOS, Sucrose'nin o klasörü kullanmasına izin vermedi. Sistem Ayarları'ndan izin verin veya başka bir klasör seçin. |
| `Permission.Folders.Reload` | Reload Library | Kütüphaneyi Yeniden Yükle |
| `PerformanceSettingPage.RemoteHint` | On macOS this also covers remote tools such as AnyDesk, TeamViewer, RustDesk and VNC viewers, and macOS Screen Sharing. | macOS'te bu, AnyDesk, TeamViewer, RustDesk ve VNC görüntüleyicileri gibi uzaktan erişim araçlarını ve macOS'in “Ekran Paylaşma” özelliğini de kapsar. |
| `PerformanceSettingPage.VirtualHint` | On macOS this also covers virtual machine apps such as Parallels, VMware Fusion, UTM and VirtualBox. | macOS'te bu, Parallels, VMware Fusion, UTM ve VirtualBox gibi sanal makine uygulamalarını da kapsar. |
| `WallpaperSettingPage.Engine.Hint.CodecBuiltIn` | The built-in player uses macOS (AVFoundation). It can't play WebM or VP9 videos, and AV1 may not work on every Mac. Choose mpv for those. | Yerleşik oynatıcı macOS'i (AVFoundation) kullanır. WebM ve VP9 videolarını oynatamaz; AV1 de her Mac'te çalışmayabilir. Bunlar için mpv'yi seçin. |

### macOS's own permission questions (`xtask/locales/infoplist.yml`, section `tr`, written by 06-72, not changed here)

| Key | English | Turkish |
|---|---|---|
| `NSAudioCaptureUsageDescription` | Sucrose listens to your Mac's sound so audio-reactive wallpapers can move with the music. It doesn't record or keep the sound. | Sucrose, sese tepki veren duvar kağıtları müzikle birlikte hareket edebilsin diye Mac'inizin sesini dinler. Sucrose sesi kaydetmez ve saklamaz. |
| `NSInputMonitoringUsageDescription` | Sucrose passes your key presses to an interactive wallpaper that asks for them. Sucrose itself doesn't store or send what you type. | Sucrose, tuş basışlarınızı bunları isteyen etkileşimli bir duvar kağıdına iletir. Sucrose'un kendisi yazdıklarınızı saklamaz ve göndermez. |
| `NSMicrophoneUsageDescription` | Sucrose gives the microphone to a web wallpaper that asks for it. Sucrose itself doesn't record or keep the sound. | Sucrose, mikrofonu onu isteyen bir web duvar kağıdına verir. Sucrose'un kendisi sesi kaydetmez ve saklamaz. |
| `NSCameraUsageDescription` | Sucrose gives the camera to a web wallpaper that asks for it. Sucrose itself doesn't record or keep the picture. | Sucrose, kamerayı onu isteyen bir web duvar kağıdına verir. Sucrose'un kendisi görüntüyü kaydetmez ve saklamaz. |
| `NSLocalNetworkUsageDescription` | Sucrose opens web addresses on your local network, such as a home automation panel, when a wallpaper uses one. | Sucrose, bir duvar kağıdı kullandığında ev otomasyonu paneli gibi yerel ağınızdaki web adreslerini açar. |
| `NSDesktopFolderUsageDescription` | Sucrose reads the wallpapers in your library when you keep it in your Desktop folder. | Sucrose, kütüphanenizi Masaüstü klasörünüzde tuttuğunuzda içindeki duvar kağıtlarını okur. |
| `NSDocumentsFolderUsageDescription` | Sucrose reads the wallpapers in your library when you keep it in your Documents folder. | Sucrose, kütüphanenizi Belgeler klasörünüzde tuttuğunuzda içindeki duvar kağıtlarını okur. |
| `NSDownloadsFolderUsageDescription` | Sucrose reads the wallpapers in your library when you keep it in your Downloads folder. | Sucrose, kütüphanenizi İndirilenler klasörünüzde tuttuğunuzda içindeki duvar kağıtlarını okur. |
| `NSRemovableVolumesUsageDescription` | Sucrose reads the wallpapers in your library when you keep it on a removable drive. | Sucrose, kütüphanenizi çıkarılabilir bir sürücüde tuttuğunuzda içindeki duvar kağıtlarını okur. |
| `NSNetworkVolumesUsageDescription` | Sucrose reads the wallpapers in your library when you keep it on a network drive. | Sucrose, kütüphanenizi bir ağ sürücüsünde tuttuğunuzda içindeki duvar kağıtlarını okur. |

## Flagged for /gsd-verify-work

- **System Audio Recording Only is English in all twelve languages** (and in the twelve of 06-73). The guide page names only the translation of "Screen & System Audio Recording". A Mac in another language likely shows a translated list name. Row RM-125 of 06-REAL-MAC.md opens that list; the name can be read there.
- **Apple's current guide names the desktop setting differently** (06-73's finding). The translations use the macOS 15 names, as the English note does. What a macOS 26 Mac shows was not seen.
- **Turkish: "Sucrose'un" in three of macOS's questions, "Sucrose'nin" in the Portal.** Input Monitoring, microphone and camera in `infoplist.yml` say "Sucrose'un kendisi". The Portal's approved texts read the name as ending in a vowel, and a test enforces that for the Portal and service files, not for `infoplist.yml`. The maintainer can pick one form for the three questions.

## Wording notes for a reviewer

- Sucrose's own word for the desktop and for the wallpaper follows each language file, also where Apple's setting name beside it uses another one (ko 데스크탑, pl biurko, pt mesa, ms hias latar, zh 墙纸).
- Some of Apple's names read unusually and are taken as the pages have them: uk "Контроль входу" (Input Monitoring), nl "Invoer vastleggen".
- Russian uses the switch name "Общий экран" for Screen Sharing; the page title says "общий доступ к экрану".
- Chinese page title says 输入监视, the list in its steps says 输入监控; the list name is used.
- Chinese uses 您, which most of the file uses (some older texts use 你).
- Audio-reactive wallpapers "don't react" instead of "stay silent", as in 06-73.

## What was run

All on Linux (this container). Nothing ran on a Mac or on Windows.

- Both `<automated>` commands of the plan as written: exit 0 (`ok 13 keys and the note in 6 languages, besides: Portal.Permission.Reopen` each). Task 1's expects the Task 2 languages to be missing and no longer applies.
- On the tree committed as `db5c81d8`: `cargo test -p sucrose-portal` 1015 passed, 0 failed; `cargo test -p xtask` 319 passed, 2 ignored; `cargo xtask localize --check` and `--review-check` exit 0; `lint.sh` (rustfmt, clippy for Linux, both Apple targets and Windows) all `ok`.
- A script found each of the 84 Apple names of the two tables above (without System Settings) on its page.
- `git ls-files --eol`: `i/lf w/lf` for the 14 files.
- Not run: the Portal, `cargo test --workspace`, `single.sh` (no `Cargo.toml` change, no new OS call).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The Turkish Input Monitoring note does not copy the `infoplist.yml` sentence exactly**
- **Found during:** Task 2, the full Portal suite. The plan's verify command runs one test and does not see it.
- **Issue:** the last sentence of `NSInputMonitoringUsageDescription` says "Sucrose'un kendisi". `turkish_inflects_sucrose_as_the_legacy_turkish_texts_do` rejects "Sucrose'un" in the Portal's Turkish file. The orchestrator asked for the same sentence in both places.
- **Fix:** the note says "Sucrose'nin kendisi yazdıklarınızı saklamaz ve göndermez." `infoplist.yml` is outside this plan and was not changed. No test rule was changed.
- **Committed in:** `db5c81d8`

**Total deviations:** 1. No product behavior changed.

## Issues Encountered

- support.apple.com answered 429 often. One page (tr-tr Local Network) failed eight tries and was read by the second pass. All 72 pages were read.

## Threat Flags

None. No new package; no `Cargo.toml` or `Cargo.lock` change.

## Known Stubs

None.

## User Setup Required

None.

## Next

06-75. MAC-03 stays open; 06-75 decides it from its table.

## Self-Check: PASSED

- Files: the twelve locale files, the review list, `xtask/src/localize.rs` and this summary are there.
- Commits: `dc9fed5f`, `db5c81d8` are ancestors of HEAD.
- Coverage block: `uat.classify-coverage` reads 4 deliverables, no error.
- `requirements-completed` stays empty; `STATE.md`, `ROADMAP.md` and `REQUIREMENTS.md` are unchanged; nothing was pushed.
