---
phase: 06-m5-macos
plan: 27
subsystem: ui
tags: [i18n, translation, macos, rtl, review-marks]

requires:
  - phase: 06-20
    provides: "the English macOS texts of the Wallpaper page and the awaited-translation filter in xtask/src/localize.rs"
  - phase: 06-21
    provides: "the English macOS texts of the other pages and dialogs"
provides:
  - "the 32 Round B Portal texts in ar, he, cs, da, de, el, es, fr, hi, id, it, ja, each marked for review"
affects: [06-28, 06-29, "Phase 8 (parity sign-off, translation review)"]

actuals:
  tokens: 23132
  tasks: 2
  commits: 3

commits: 3
plan_head_before: c9ca1b819731eb681a271952ec04b27fbeb200a7
plan_head_after: fc0004c7984870f7a73e09b8346708b4bfd8202f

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

key-decisions:
  - "Texts that name a macOS thing use Apple's name for it (from knowledge, not checked on a Mac); Sucrose's own words follow the language file, so German and Italian keep 'Desktop' rather than Apple's 'Schreibtisch' and 'Scrivania'"
  - "No decision number was taken: docs/DECISIONS.md is unchanged"

requirements-completed: []

coverage:
  - id: D1
    description: "Each of the twelve languages has the 32 Round B keys, in English order, with the same placeholders and no bidirectional control character or carriage return"
    requirement: "MAC-04"
    verification:
      - kind: other
        ref: "plan 06-27 Task 1 and Task 2 verify commands (key, order, placeholder, mark and localize --check script)"
        status: pass
      - kind: unit
        ref: "cargo test -p sucrose-portal i18n (38 passed, with every_language_resolves_the_required_keys)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The review marks of the twelve languages are recorded after their last text edit"
    verification:
      - kind: other
        ref: "cargo xtask localize --review-check (exit 0); cargo test -p xtask (287 passed)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The wording is correct in each language and uses the names macOS shows"
    requirement: "MAC-04"
    verification: []
    human_judgment: true
    rationale: "Machine translation that no speaker has read; the Apple terms come from memory"
  - id: D4
    description: "The new texts fit their rows and dialogs in the Portal, Arabic and Hebrew included"
    verification: []
    human_judgment: true
    rationale: "The Portal was not started in this plan"

duration: 11 min
completed: 2026-12-24
status: complete
---

# Phase 6 Plan 27: Round B texts in twelve languages Summary

**The 32 macOS and Linux Portal texts of Round B now read in Arabic, Hebrew, Czech, Danish, German, Greek, Spanish, French, Hindi, Indonesian, Italian and Japanese, all marked as machine translations that need review.**

## Performance

- **Duration:** 11 min
- **Started:** 2026-12-24T13:31:00Z
- **Completed:** 2026-12-24T13:42:00Z
- **Tasks:** 2
- **Files modified:** 13

## Accomplishments

- 384 texts added (32 keys in 12 languages), each file's existing lines unchanged.
- 384 review marks added to `apps/sucrose-portal/translation-review.yml`.
- No `same-as-english` entry was needed.
- `localize --check` now reports only the 384 missing keys of the twelve languages of 06-28, with 0 stale files.

## Task Commits

1. **Task 1: AR, HE, CS, DA, DE, EL** - `0c16862c` (feat)
2. **Task 2: ES, FR, HI, ID, IT, JA** - `286522c8` (feat)
3. **Greek wording fix found in the read-back** - `fc0004c7` (fix)

## What was run

- Task 1 verify (run twice: the task, then the tracer gate) and Task 2 verify (run twice: before and after three wording edits): pass.
- `cargo fmt --all` (no change), `cargo clippy --workspace --all-targets -- -D warnings` (exit 0).
- `cargo test -p xtask` (287 passed, 0 failed), `cargo test -p sucrose-portal i18n` (38 passed, 0 failed).
- `cargo xtask localize --review-check` (exit 0).
- Not run: `cargo test --workspace` (the orchestrator's gate), the Portal, any Linux container or macOS check (no Rust file changed).
- All texts were read back once against the English ones from the files (placeholders, negations, macOS names).

## macOS terms chosen

From knowledge of Apple's wording, not checked against a Mac. `(?)` marks the ones I am not sure of.

| Language | System Settings | Login Items | Allow in the Background | Low Power Mode | menu bar | Finder | Applications |
|---|---|---|---|---|---|---|---|
| ar | إعدادات النظام | عناصر تسجيل الدخول | السماح في الخلفية (?) | نمط الطاقة المنخفضة | شريط القوائم | Finder | التطبيقات |
| he | הגדרות המערכת | פריטי התחברות | אפשר ברקע (?) | מצב צריכת חשמל נמוכה (?) | שורת התפריטים | Finder | יישומים |
| cs | Nastavení systému | Položky přihlášení (?) | Povolit na pozadí | režim nízké spotřeby | řádek nabídek | Finder | Aplikace |
| da | Systemindstillinger | Loginemner (?) | Tillad i baggrunden | Strømbesparende tilstand (?) | menulinjen | Finder | Programmer |
| de | Systemeinstellungen | Anmeldeobjekte | Im Hintergrund erlauben | Stromsparmodus | Menüleiste | Finder | Programme |
| el | Ρυθμίσεις συστήματος | Στοιχεία σύνδεσης (?) | Να επιτρέπεται στο παρασκήνιο (?) | Λειτουργία χαμηλής ισχύος | γραμμή μενού | Finder | Εφαρμογές |
| es | Ajustes del Sistema | Ítems de inicio (?) | Permitir en segundo plano | modo de bajo consumo | barra de menús | Finder | Aplicaciones |
| fr | Réglages Système | Ouverture | Autoriser en arrière-plan | mode Économie d'énergie | barre des menus | Finder | Applications |
| hi | सिस्टम सेटिंग्ज़ (?) | लॉगइन आइटम (?) | बैकग्राउंड में अनुमति दें (?) | लो पावर मोड | मेनू बार | Finder | ऐप्लिकेशन |
| id | Pengaturan Sistem | Item Masuk (?) | Izinkan di Latar Belakang (?) | Mode Daya Rendah | bar menu (?) | Finder | Aplikasi |
| it | Impostazioni di Sistema | Elementi login | Consenti in background | modalità Risparmio energetico (?) | barra dei menu | Finder | Applicazioni |
| ja | システム設定 | ログイン項目 | バックグラウンドでの実行を許可 | 低電力モード | メニューバー | Finder | アプリケーション |

Also unsure: the name of the Wallpaper pane in Danish (`Baggrund`). The other pane names used are ar خلفية الشاشة, he טפט, cs Tapeta, de Hintergrundbild, el Ταπετσαρία, es Fondo de pantalla, fr Fond d'écran, hi वॉलपेपर, id Wallpaper, it Sfondo, ja 壁紙.

## Wording notes for a reviewer

- Spanish: the app's own Settings stays "Configuración" (as the file had it); only macOS's own app is "Ajustes del Sistema", which is Spain's wording.
- Japanese: "window" is Apple's "ウインドウ"; the legacy file writes "ウィンドウ".
- The quotes around "Allow in the Background" are each language's own; Japanese uses 「」.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Wording] Two Greek button texts reworded after the Task 1 commit**
- **Found during:** the read-back after Task 2
- **Issue:** "Keep Icons Visible" and "Keep Icons Hidden" were stiff noun phrases
- **Fix:** reworded like "Keep It Off" beside them; Greek marks recorded again
- **Files modified:** `apps/sucrose-portal/locales/sucrose.el.yml`, `apps/sucrose-portal/translation-review.yml`
- **Verification:** `localize --check`, `--review-check`, the xtask and i18n tests
- **Committed in:** `fc0004c7`

---

**Total deviations:** 1 auto-fixed.
**Impact on plan:** none; one extra commit.

The Task 1 commit was amended once right after it was made, to drop a trailer line this repository's plan commits do not carry. Nothing had been pushed.

## Issues Encountered

None.

## Known Stubs

None. The twelve languages still without these texts are 06-28's work.

## User Setup Required

None.

## Next

- Not proven yet: no speaker has read the texts; the Portal was not started, so wrapping, button widths, the Title Case look and the order of left-to-right runs ("macOS", "Sucrose", "Finder") in Arabic and Hebrew were not seen; the names macOS itself shows were not compared on a Mac. No runner line proves any of these. The runner legs of 06-29 prove only that the locale tests pass there.
- 06-28 translates the other twelve languages (Turkish among them) and removes `AWAITING_TRANSLATION`.
- No later plan needs a new name from this one.

## Self-Check: PASSED

- 12 locale files and `translation-review.yml` present, `i/lf w/lf`.
- Commits `0c16862c`, `286522c8`, `fc0004c7` are ancestors of HEAD.
- `Cargo.lock` still has 977 packages.
