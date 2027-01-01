---
phase: 06-m5-macos
plan: 73
subsystem: ui
tags: [i18n, translation, macos, tcc, permissions, review-marks]

requires:
  - phase: 06-m5-macos
    provides: "The English Round D texts of 06-58, 06-62, 06-69 and 06-71, the awaited-translation filter in xtask/src/localize.rs, 06-72's sentences of macOS's own questions and 06-72's copies of Apple's Files and Folders page"
provides:
  - "The fourteen new Portal texts of Round D and the corrected VP9 note in ar, he, cs, da, de, el, es, fr, hi, id, it, ja, each marked for review"
  - "Apple's names of nine System Settings words per language, for 06-74 to follow the same method"
affects: [06-74, 06-75, "Phase 8 (parity sign-off, translation review)"]

actuals:
  # chars/4 over the diff of this plan's commits only; the files read and the output are not counted.
  tokens: 27000
  tasks: 2
  commits: 3

plan_head_before: 214d909af5440819516d6503932b9d82cc04cc7c
plan_head_after: a17053e6bc9f1dd7dd826f00659a0bbfd1560e22
commits: 3

tech-stack:
  added: []
  patterns: []

key-files:
  created: []
  modified:
    - apps/sucrose-portal/locales/sucrose.ar.yml
    - apps/sucrose-portal/locales/sucrose.he.yml
    - apps/sucrose-portal/locales/sucrose.cs.yml
    - apps/sucrose-portal/locales/sucrose.da.yml
    - apps/sucrose-portal/locales/sucrose.de.yml
    - apps/sucrose-portal/locales/sucrose.el.yml
    - apps/sucrose-portal/locales/sucrose.es.yml
    - apps/sucrose-portal/locales/sucrose.fr.yml
    - apps/sucrose-portal/locales/sucrose.hi.yml
    - apps/sucrose-portal/locales/sucrose.id.yml
    - apps/sucrose-portal/locales/sucrose.it.yml
    - apps/sucrose-portal/locales/sucrose.ja.yml
    - apps/sucrose-portal/translation-review.yml
    - apps/sucrose-portal/src/i18n.rs

key-decisions:
  - "System Audio Recording Only stays English inside the language's quotation marks: none of the Apple pages read names that list, in any language"
  - "Names come from the macOS 15 version of Apple's Desktop & Dock page, because the current version renames the setting the English note names"
  - "The Japanese word rule of the Portal's tests takes 画面共有 out before it looks for 画面, as it already does for the Windows names of two screens"

requirements-completed: []

coverage:
  - id: D1
    description: "Twelve languages have the fourteen new Round D keys and the corrected VP9 note, in the order of the English file, without bidirectional control characters or carriage returns, each marked for review"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "the verify commands of 06-73 Task 1 and Task 2 (exit 0, 'ok 13 keys and the note in 6 languages, besides: Portal.Permission.Reopen')"
        status: pass
      - kind: unit
        ref: "cargo test -p sucrose-portal (1014 passed); cargo test -p xtask (320 passed, 2 ignored); cargo xtask localize --review-check (exit 0)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The names of macOS's switches and lists are the ones Apple's guide of each language uses, except System Audio Recording Only, which no page names"
    requirement: MAC-03
    verification: []
    human_judgment: true
    rationale: "Read from Apple's public pages (tables below), not compared with System Settings on a Mac"
  - id: D3
    description: "The wording is correct in each language and fits its notes, buttons and toast"
    requirement: MAC-03
    verification: []
    human_judgment: true
    rationale: "Machine translation that no speaker has read (backstop truth of the plan); the Portal was not started"
  - id: D4
    description: "The Japanese word rule lets macOS's name for Screen Sharing through and still rejects 画面 as a word for a monitor"
    requirement: MAC-03
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/i18n.rs#japanese_names_a_screen_a_default_and_a_corrupt_theme_with_the_legacy_words"
        status: pass
    human_judgment: false

duration: "about 2h 20min, most of it waiting for Apple's pages"
completed: 2027-01-01
status: complete
---

# Phase 6 Plan 73: Round D texts in the first twelve languages Summary

**The Portal's Round D notes about macOS permissions, the two performance hints and the corrected VP9 note now read in twelve languages, all marked for review. No speaker has read them and the Portal was not started.**

## Performance

- **Duration:** about 2 h 20 min (the site limits how fast its pages can be read)
- **Completed:** 2027-01-01T18:02Z (last check)
- **Tasks:** 2 of 2
- **Files modified:** 14

## Accomplishments

- 180 texts: fourteen new keys (the thirteen of the plan and `Portal.Permission.Reopen`) and the rewritten `CodecBuiltIn` note, in ar, he, cs, da, de, el, es, fr, hi, id, it, ja.
- `cargo xtask localize --check` now reports only the 168 missing keys of the twelve languages of 06-74 (14 each). It still ends with exit code 1.
- The last sentence of the Input Monitoring note is, in all twelve languages, the one of `xtask/locales/infoplist.yml`, so the note and macOS's question say it alike (checked by a script).

## Task Commits

1. **Task 1: AR, HE, CS, DA, DE, EL (tracer)** - `c92a917e` (feat). The tracer gate ran Task 1's verify command again after the commit: exit 0.
2. **Task 2: ES, FR, HI, ID, IT, JA** - `09c82974` (feat).
3. **Japanese word rule** - `a17053e6` (test), see Deviations.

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
| System Audio Recording Only | `mchld6aa7d23` (does not name it) |
| System Settings | every page above |

| Language (locale) | System Settings | Input Monitoring | Accessibility | Local Network | Files and Folders |
|---|---|---|---|---|---|
| ar (ar-ae) | إعدادات النظام | مراقبة الإدخال | تسهيلات الاستخدام | الشبكة المحلية | الملفات والمجلدات |
| he (he-il) | הגדרות המערכת | ניטור קלט | נגישות | רשת מקומית | קבצים ותיקיות |
| cs (cs-cz) | Nastavení systému | Monitorování vstupu | Zpřístupnění | Místní síť | Soubory a složky |
| da (da-dk) | Systemindstillinger | Overvågning af input | Tilgængelighed | Lokalt netværk | Arkiver & mapper |
| de (de-de) | Systemeinstellungen | Eingabeüberwachung | Bedienungshilfen | Lokales Netzwerk | Dateien & Ordner |
| el (el-gr) | Ρυθμίσεις συστήματος | Παρακολούθηση εισόδου | Προσβασιμότητα | Τοπικό δίκτυο | Αρχεία και φάκελοι |
| es (es-es) | Ajustes del Sistema | Monitorización de entrada | Accesibilidad | Red local | Archivos y carpetas |
| fr (fr-fr) | Réglages Système | Surveillance de l'entrée | Accessibilité | Réseau local | Fichiers et dossiers |
| hi (hi-in) | सिस्टम सेटिंग्ज़ | इनपुट मॉनिटरिंग | ऐक्सेसिबिलिटी | स्थानीय नेटवर्क | फ़ाइल और फ़ोल्डर |
| id (id-id) | Pengaturan Sistem | Pengawasan Input | Aksesibilitas | Jaringan Lokal | File & Folder |
| it (it-it) | Impostazioni di Sistema | Monitoraggio input | Accessibilità | Rete locale | File e cartelle |
| ja (ja-jp) | システム設定 | 入力監視 | アクセシビリティ | ローカルネットワーク | ファイルとフォルダ |

| Language | Click wallpaper to reveal desktop | Only in Stage Manager | Screen Sharing |
|---|---|---|---|
| ar | انقر على خلفية الشاشة لكشف سطح المكتب | في منظم الواجهة فقط | مشاركة الشاشة |
| he | לחיצה על תמונת הרקע לחשיפת המכתבה | ב״מנהל התצוגה״ בלבד | שיתוף מסך |
| cs | Kliknutím na tapetu zobrazovat plochu | Jen ve Stage Manageru | Sdílení obrazovky |
| da | Klik på baggrunden for at vise skrivebordet | Kun i Organisator | Skærmdeling |
| de | Zum Anzeigen des Schreibtischs auf Hintergrundbild klicken | Nur in Stage Manager | Bildschirmfreigabe |
| el | Κάντε κλικ στην ταπετσαρία για εμφάνιση του γραφείου εργασίας | Μόνο στο Προσκήνιο | Κοινή χρήση οθόνης |
| es | Hacer clic en el fondo de pantalla para mostrar el escritorio | Solo en el organizador visual | Compartir pantalla |
| fr | Cliquer sur le fond d'écran pour afficher le bureau | Uniquement dans Stage Manager | Partage d'écran |
| hi | डेस्कटॉप को दिखाने के लिए वॉलपेपर पर क्लिक करें | केवल स्टेज मैनेजर में | स्क्रीन शेयरिंग |
| id | Klik wallpaper untuk memperlihatkan desktop | Hanya di Pengelola Sorotan | Berbagi Layar |
| it | Fai clic sullo sfondo per mostrare la scrivania | Solo in Stage Manager | Condivisione Schermo |
| ja | 壁紙をクリックしてデスクトップを表示 | ステージマネージャ使用時のみ | 画面共有 |

Apostrophes are written as each language file has them (straight in French), not as Apple's page has them.

## Flagged for /gsd-verify-work

- **System Audio Recording Only is English in all twelve languages.** No page read names the list: the guide page names only "Screen & System Audio Recording" (its translation). A Mac in another language likely shows a translated name, so the note may not match the screen. Row RM-125 of 06-REAL-MAC.md opens that list; the name can be read there.
- **Apple's current guide names the desktop setting differently.** The current English version of `mchlp1119` has a "Show Desktop" menu with "Only in Stage Manager on Click". The macOS 15 and 14 versions have "Click wallpaper to reveal desktop" and "Only in Stage Manager", which the English note and these translations use. What a macOS 26 Mac shows was not seen. The English text was not changed.

## Wording notes for a reviewer

- Sucrose's own word for the desktop follows each language file, also where Apple's setting name beside it uses another one (he מכתבה, de Schreibtisch, it scrivania).
- Czech and German page titles word Input Monitoring differently from the list name; the list name of the page's steps is used.
- Japanese keeps Apple's spelling ファイルとフォルダ inside the list name; Sucrose's own text writes フォルダー.
- Greek writes "Finder" with a neuter article, as the file already does.

## What was run

All on Linux (this container). Nothing ran on a Mac or on Windows.

- Both `<automated>` commands of the plan as written: exit 0 (`ok 13 keys and the note in 6 languages, besides: Portal.Permission.Reopen` each). Task 2's ran again after its commit. Task 1's expects the Task 2 languages to be missing and no longer applies.
- On the committed code (`a17053e6`): `cargo test -p sucrose-portal` 1014 passed, 0 failed; `cargo test -p xtask` 320 passed, 2 ignored; `localize --review-check` exit 0; `localize --check` exit 1 with the 168 awaited keys only.
- `lint.sh` (rustfmt, clippy for Linux, both Apple targets and Windows) before `a17053e6` was committed: all `ok`.
- `git ls-files --eol`: `i/lf w/lf` for the 13 locale and review files.
- Not run: the Portal, `cargo test --workspace`.

## Deviations from Plan

**1. [Rule 3 - Blocking] `apps/sucrose-portal/src/i18n.rs` changed, outside the plan's files.**
- **Found during:** the full Portal suite after Task 2. The plan's verify command runs one test and does not see it.
- **Issue:** `japanese_names_a_screen_a_default_and_a_corrupt_theme_with_the_legacy_words` rejects 画面 in any Rust-only Japanese text. Apple's name for Screen Sharing is 画面共有, and the plan requires Apple's name.
- **Fix:** 画面共有 joins the OS names the test takes out before it looks (ロック画面, サインイン画面).
- **Committed in:** `a17053e6`

**Total deviations:** 1. No product behavior changed.

## Issues Encountered

- support.apple.com answered 429 often. The first fetch job was stopped at its one-hour limit with 31 pages missing; a second, slower job read them all.

## Threat Flags

None. No new package; no `Cargo.toml` or `Cargo.lock` change.

## Known Stubs

None. The other twelve languages show English for these texts until 06-74.

## User Setup Required

None.

## Next

06-74: ko, ms, nb, nl, pl, pt, ro, ru, sv, tr, uk, zh, and the end of `AWAITING_TRANSLATION`. The same pages per locale give the names; allow about a page a minute. MAC-03 stays open; 06-75 decides it from its table.

## Self-Check: PASSED

- Files: the twelve locale files and this summary are there.
- Commits: `c92a917e`, `09c82974`, `a17053e6` are ancestors of HEAD.
- Coverage block: `uat.classify-coverage` reads 4 deliverables.
- `requirements-completed` stays empty; `STATE.md`, `ROADMAP.md` and `REQUIREMENTS.md` are unchanged; nothing was pushed.
