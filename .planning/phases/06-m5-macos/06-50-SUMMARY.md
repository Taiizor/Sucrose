---
phase: 06-m5-macos
plan: 50
subsystem: ui
tags: [i18n, translation, macos, safari, wkwebview, review-marks, xtask]

requires:
  - phase: 06-m5-macos
    provides: "06-40: the sixteen English texts and the awaited-translation filter in xtask/src/localize.rs; 06-49: the same texts in twelve languages and the method for Apple's names"
provides:
  - "The sixteen Round C Portal texts in ko, ms, nb, nl, pl, pt, ro, ru, sv, tr, uk, zh, each marked for review: all 24 non-English languages now have them"
  - "cargo xtask localize --check exits 0 with no problem in any language; the locale test of xtask checks every file again (no awaited-translation filter)"
affects: [06-51, "Phase 8 (parity sign-off, translation review)"]

actuals:
  tokens: 12182
  tasks: 2
  commits: 2
commits: 2
plan_head_before: e47965005278b34c552f8fbbee603298a2257765
plan_head_after: ddc3a61f9b74305b4bd0a09b31d73792d4824325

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
  - "Web Inspector stays English inside the language's quotation marks: Apple's Safari developer help shows the name only in English under all twelve locales"
  - "Built-in keeps the engine label each language file already has"
  - "Where Apple's two Safari pages spell the checkbox differently (Romanian), the spelling of the Advanced settings page is used"
  - "Polish, Russian and Ukrainian name the architecture in quotation marks after the word for platform, so that the Apple name needs no grammatical case"

requirements-completed: []

coverage:
  - id: D1
    description: "Each of the twelve languages has the sixteen Round C keys, in English order, with the same placeholders, no bidirectional control character or carriage return, each marked for review; the Turkish review section holds these sixteen only"
    requirement: "MAC-02"
    verification:
      - kind: other
        ref: "plan 06-50 Task 1 and Task 2 verify commands (key, order, placeholder, mark and localize --check script)"
        status: pass
      - kind: unit
        ref: "cargo test -p sucrose-portal -- i18n (38 passed)"
        status: pass
      - kind: other
        ref: "cargo xtask localize --review-check (exit 0)"
        status: pass
    human_judgment: false
  - id: D2
    description: "cargo xtask localize --check exits 0 and the awaited-translation filter is gone"
    requirement: "MAC-02"
    verification:
      - kind: unit
        ref: "xtask/src/localize.rs#the_committed_locale_files_have_no_problem (cargo test -p xtask localize: 36 passed, 1 ignored)"
        status: pass
      - kind: other
        ref: "cargo -q xtask localize --check (exit 0, only 'is current' lines)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The names of Safari's menus and panes are the ones Apple's guide of each language uses"
    requirement: "MAC-02"
    verification: []
    human_judgment: true
    rationale: "Read from Apple's public pages (table below), not compared on a Mac"
  - id: D4
    description: "The wording is correct in each language and fits its rows, toast and tooltip"
    requirement: "MAC-02"
    verification: []
    human_judgment: true
    rationale: "Machine translation that no speaker has read (backstop truth of the plan); the Portal was not started"

duration: 26min
completed: 2026-12-25
status: complete
---

# Phase 6 Plan 50: Round C texts in the last twelve languages Summary

**The sixteen Portal texts about a Mac's engines now read in Korean, Malay, Norwegian, Dutch, Polish, Portuguese, Romanian, Russian, Swedish, Turkish, Ukrainian and Chinese, and the locale check passes with no exception.**

## Performance

- **Duration:** about 26 min, most of it waiting for Apple's pages (the site limits the request rate)
- **Started:** 2026-12-25T22:12:00Z
- **Completed:** 2026-12-25T22:38:00Z
- **Tasks:** 2
- **Files modified:** 14

## Accomplishments

- 192 texts added (16 keys in 12 languages), machine translation that needs review.
- `cargo xtask localize --check` exits 0: every generated file is current and no language has a problem.
- `AWAITING_TRANSLATION`, `is_awaiting_translation` and the test `an_awaited_translation_is_told_from_any_other_problem` are removed.

## Task Commits

1. **Task 1: KO, MS, NB, NL, PL, PT (tracer)** - `356dc99f` (feat). The tracer gate ran Task 1's verify command again after the commit: passed.
2. **Task 2: RO, RU, SV, TR, UK, ZH and the filter** - `ddc3a61f` (feat).

## Apple's names, per language

Pages, all under `https://support.apple.com/<locale>/`, read on 2026-12-25 (UTC), nothing of the project in a request:

| Short name | Path | What was read |
|---|---|---|
| Developer tools page | `guide/safari/sfri20948/mac` | Develop menu, Safari Settings, Advanced, the checkbox |
| Advanced page | `guide/safari/ibrw1075/mac` | the checkbox as the pane lists it |
| Developer help | `guide/safari-developer/welcome/mac` | Web Inspector (English under every locale) |
| Apple silicon page | `116943` | Apple silicon |

Each language read all four pages of its locale.

| Language (locale) | Develop menu | Show features for web developers | Settings, Advanced | Apple silicon | Built-in label |
|---|---|---|---|---|---|
| ko (ko-kr) | 개발자용 | 웹 개발자를 위한 기능 보기 | 설정, 고급 | Apple Silicon | 내장 |
| ms (ms-my) | Bangunkan | Tunjukkan ciri untuk pembangun web | Seting, Lanjutan | Apple silicon | Terbina dalam |
| nb (no-no) | Utvikle | Vis funksjoner for nettutviklere | Innstillinger, Avansert | Apple-chip | Innebygd |
| nl (nl-nl) | Ontwikkel | Toon functies voor webontwikkelaars | Instellingen, Geavanceerd | Apple silicon | Ingebouwd |
| pl (pl-pl) | Programowanie | Pokaż funkcje dla deweloperów www | Ustawienia, Zaawansowane | układ scalony Apple | Wbudowany |
| pt (pt-br) | Desenvolvedor | Mostre recursos para desenvolvedores da web | Ajustes, Avançado | Apple Silicon | Integrado |
| ro (ro-ro) | Dezvoltare | Afișați funcționalitățile pentru dezvoltatorii web | Configurări, Avansat | cip Apple | Încorporat |
| ru (ru-ru) | Разработка | Показывать функции для веб-разработчиков | Настройки, Дополнения | чип Apple | Встроенный |
| sv (sv-se) | Utvecklare | Visa funktioner för webbutvecklare | Inställningar, Avancerat | Apple-chip | Inbyggd |
| tr (tr-tr) | Geliştirme | Web geliştiriciler için özellikleri göster | Ayarlar, İleri Düzey | Apple Silicon | Yerleşik |
| uk (uk-ua) | Розробка | Показати функції для веброзробників | Параметри, Експертні | процесор Apple | Вбудований |
| zh (zh-cn) | 开发 | 显示网页开发者功能 | 设置、高级 | Apple芯片 | 内置 |

- Web Inspector has no name of its own on Apple's pages in any of the twelve languages, so every file keeps "Web Inspector" in quotation marks.
- The Romanian developer tools page writes "Afișează funcționalități pentru dezvoltatorii web"; the Advanced page's spelling is used.
- Apple's Chinese page writes "Apple 芯片" with a space; the Chinese file puts no space between Chinese and Latin text.

## Turkish texts, for the end-of-round question of 06-51

| Key (without `Portal.`) | English | Turkish |
|---|---|---|
| `WallpaperSettingPage.Engine.Hint.Architecture` | This Sucrose package has no %{engine} for %{architecture}. Download the universal Sucrose, or the %{architecture} one, from the release page. | Bu Sucrose paketinde %{architecture} için %{engine} yok. Sürüm sayfasından evrensel Sucrose'yi veya %{architecture} için olanı indirin. |
| `WallpaperSettingPage.Engine.Hint.OpenRelease` | Open Release Page | Sürüm Sayfasını Aç |
| `WallpaperSettingPage.Engine.Architecture.AppleSilicon` | Apple silicon | Apple Silicon |
| `WallpaperSettingPage.Engine.Architecture.Intel` | Intel | Intel |
| `WallpaperSettingPage.Engine.WebKit.Note` | WKWebView is Apple's Safari engine. Some wallpapers made for Chromium can look or behave differently. Use CEF for those. | WKWebView, Apple'ın Safari motorudur. Chromium için yapılmış bazı duvar kağıtları farklı görünebilir veya farklı davranabilir. Bunlar için CEF kullanın. |
| `WallpaperSettingPage.Engine.WebKit.NoArguments` | WKWebView has no command-line switches, so there is nothing to edit here. Switches apply to CEF only. | WKWebView motorunda komut satırı anahtarı yoktur, bu yüzden burada düzenlenecek bir şey yok. Anahtarlar yalnızca CEF için geçerlidir. |
| `WallpaperSettingPage.HardwareAcceleration.WebKit` | WKWebView manages this itself. | Bunu WKWebView kendisi yönetir. |
| `WallpaperSettingPage.Engine.BuiltIn.Ready` | Built-in is ready. Uses macOS's own player (AVFoundation). | Yerleşik motor hazır. macOS'in kendi oynatıcısını (AVFoundation) kullanır. |
| `WallpaperSettingPage.Engine.Hint.CodecBuiltIn` | The built-in player uses macOS (AVFoundation). It can't play WebM videos, and VP9 or AV1 may not work on every Mac. Choose mpv for those. | Yerleşik oynatıcı macOS'i (AVFoundation) kullanır. WebM videolarını oynatamaz; VP9 veya AV1 de her Mac'te çalışmayabilir. Bunlar için mpv'yi seçin. |
| `OtherSettingPage.Developer.PortNote` | Applies to CEF. WKWebView wallpapers are inspected with Safari. | CEF için geçerlidir. WKWebView duvar kağıtları Safari ile incelenir. |
| `OtherSettingPage.Developer.WebKitNote` | To inspect a WKWebView wallpaper, turn on Default Developer Tools and restart the wallpaper. Then open Safari, turn on Show features for web developers in Safari Settings, Advanced, and choose this Mac in the Develop menu. | Bir WKWebView duvar kağıdını incelemek için “Varsayılan Geliştirici Araçları” seçeneğini açın ve duvar kağıdını yeniden başlatın. Ardından Safari'yi açın, Safari Ayarları'nın İleri Düzey bölümünde “Web geliştiriciler için özellikleri göster” seçeneğini açın ve Geliştirme menüsünde bu Mac'i seçin. |
| `OtherSettingPage.Developer.InspectorTip` | WKWebView wallpapers open in Safari's Web Inspector. See the note below. | WKWebView duvar kağıtları Safari'nin “Web Inspector” aracında açılır. Aşağıdaki nota bakın. |
| `FallbackToast.Codec.Title` | Built-in can't play this video. | Yerleşik oynatıcı bu videoyu oynatamıyor. |
| `FallbackToast.Codec.Body` | macOS's built-in player can't play this video format. Playing with %{fallback} instead. | macOS'in yerleşik oynatıcısı bu video biçimini oynatamıyor. Bunun yerine %{fallback} ile oynatılıyor. |
| `FallbackToast.Codec.UseMpv` | Use mpv for Videos | Videolar İçin mpv Kullan |
| `Enum.EngineType.WebKit` | WKWebView | WKWebView |

## Same as English (translation-review.yml)

| Key (without `Portal.`) | Languages | Reason |
|---|---|---|
| `Enum.EngineType.WebKit` | all twelve | "WKWebView" is a product name |
| `WallpaperSettingPage.Engine.Architecture.Intel` | all twelve | "Intel" is a company name |
| `WallpaperSettingPage.Engine.Architecture.AppleSilicon` | ms, nl | Apple's own pages in these languages keep "Apple silicon" |

## Wording notes for a reviewer

- "Default Developer Tools" in the inspector note is the language's own label of that Sucrose setting (legacy file, without the colon). The Russian legacy label writes one letter of its last word as a Latin "P"; the new text uses the Cyrillic letter.
- "Open Release Page" is the text each file already has for the Update window.
- "Videos" in "Use mpv for Videos" is each language's ordinary word for videos, not the wallpaper type's English name.
- Safari stays "Safari" everywhere, also where Apple adds a word for browser (Chinese).

## What was run

- Both `<automated>` commands of the plan, copied unchanged into scratch scripts, exit 0 (`ok 16 keys in 6 languages` each); Task 1's ran before and after its commit.
- `cargo test -p sucrose-portal -- i18n` (38 passed), `cargo test -p xtask localize` (36 passed, 1 ignored), `cargo xtask localize --review-check` (exit 0).
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` (exit 0).
- Not run: the Linux container (no `cfg`-gated code changed), `cargo test --workspace` and `cargo xtask ci` (the orchestrator's gate), the Portal, anything on a Mac.
- `git ls-files --eol`: `i/lf w/lf` for all 14 files.

## Decisions Made

No entry in docs/DECISIONS.md: no decision id was taken. See `key-decisions` above.

## Deviations from Plan

No auto-fix was needed. Smaller differences:

- "built-in" is not taken from Apple's pages: it keeps the engine label each file has (orchestrator's note for this plan), so no Apple page was read for it.
- The plan's precondition about earlier plans was lifted by the orchestrator: 06-48 waits at its CI checkpoint. It is not marked here.
- MAC-02 stays unmarked and REQUIREMENTS.md unchanged: 06-51 decides it.

---

**Total deviations:** 0 auto-fixed.
**Impact on plan:** none.

## Issues Encountered

- support.apple.com limited the request rate; the first fetch run was stopped and started again with fewer pages and longer pauses. Every page used returned 200.

## Threat Flags

None. No new package, Cargo.lock untouched (T-06-SC); placeholders and control characters are checked by the verify commands (T-06-102).

## Known Stubs

None.

## User Setup Required

None.

## Names later plans rely on

Removed: `AWAITING_TRANSLATION`, `is_awaiting_translation`, `an_awaited_translation_is_told_from_any_other_problem` (xtask/src/localize.rs). `the_committed_locale_files_have_no_problem` keeps its name. No new name. From here on a new Portal key without its 24 translations fails that test.

## Next

- 06-51: the Turkish table above is for the maintainer's end-of-round question.
- Not proven: no speaker has read the texts; the Portal was not started, so wrapping and button widths were not seen. No runner line proves either.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-25*

## Self-Check: PASSED

The SUMMARY file exists and the two task commits (356dc99f, ddc3a61f) are ancestors of HEAD.
