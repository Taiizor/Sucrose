---
phase: 06-m5-macos
plan: 49
subsystem: ui
tags: [i18n, translation, macos, safari, wkwebview, review-marks]

requires:
  - phase: 06-m5-macos
    provides: "06-40: the sixteen English texts and the awaited-translation filter in xtask/src/localize.rs; 06-43: the pages that show the five codec and built-in texts, with the two texts changed by 06-CONTEXT D-59"
provides:
  - "The sixteen Round C Portal texts in ar, he, cs, da, de, el, es, fr, hi, id, it, ja, each marked for review"
  - "Apple's wording per language for Safari's developer menu, its checkbox and the Advanced pane, for 06-50 to follow the same method"
affects: [06-50, 06-51, "Phase 8 (parity sign-off, translation review)"]

actuals:
  tokens: 12320
  tasks: 2
  commits: 2
commits: 2
plan_head_before: 5e43bf91094b716b8b14e05160a05f4904106c13
plan_head_after: bc532351281c8025e9da5ea5e955146fc3502b13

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
  - "Web Inspector stays English inside the language's quotation marks: Apple's Safari developer help shows the name only in English under all twelve locales"
  - "Built-in follows the engine label each language file already has, also where Apple's help uses another word, so that the text names the choice the person sees in the row"
  - "Where Apple's two Safari pages spell the checkbox differently (German, Italian), the spelling of the Advanced settings page is used"

requirements-completed: []

coverage:
  - id: D1
    description: "Each of the twelve languages has the sixteen Round C keys, in English order, with the same placeholders, no bidirectional control character or carriage return, each marked for review"
    requirement: "MAC-02"
    verification:
      - kind: other
        ref: "plan 06-49 Task 1 and Task 2 verify commands (key, order, placeholder, mark and localize --check script)"
        status: pass
      - kind: unit
        ref: "cargo test -p sucrose-portal -- i18n (38 passed); cargo test -p xtask -- localize (37 passed, 1 ignored)"
        status: pass
      - kind: other
        ref: "cargo xtask localize --review-check (exit 0)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The names of Safari's menus and panes are the ones Apple's guide of each language uses"
    requirement: "MAC-02"
    verification: []
    human_judgment: true
    rationale: "Read from Apple's public pages (table below), not compared on a Mac"
  - id: D3
    description: "The wording is correct in each language and fits its rows, toast and tooltip"
    requirement: "MAC-02"
    verification: []
    human_judgment: true
    rationale: "Machine translation that no speaker has read (backstop truth of the plan); the Portal was not started"

duration: 43min
completed: 2026-12-25
status: complete
---

# Phase 6 Plan 49: Round C texts in the first twelve languages Summary

**The sixteen Portal texts about a Mac's engines now read in Arabic, Hebrew, Czech, Danish, German, Greek, Spanish, French, Hindi, Indonesian, Italian and Japanese, all marked for review, with Safari's menu names taken from Apple's pages in each language.**

## Performance

- **Duration:** about 43 min, most of it waiting for Apple's pages (the site limits the request rate)
- **Started:** 2026-12-25T21:21:58Z
- **Completed:** 2026-12-25T22:05:00Z
- **Tasks:** 2
- **Files modified:** 13

## Accomplishments

- 192 texts added (16 keys in 12 languages), machine translation that needs review.
- `cargo xtask localize --check` now reports only the 192 missing keys of the twelve languages of 06-50.
- The two texts changed by 06-CONTEXT D-59 (the codec note and the codec toast body) were translated as sucrose.en.yml has them now; AV1 stays a name.

## Task Commits

1. **Task 1: AR, HE, CS, DA, DE, EL (tracer)** - `291c345d` (feat). The tracer gate reran Task 1's verify command after the commit: passed.
2. **Task 2: ES, FR, HI, ID, IT, JA** - `bc532351` (feat). It also changes one pronoun of the Greek codec toast body; the Greek marks were recorded again after that edit.

## Apple's names, per language

Pages (all under `https://support.apple.com/<locale>/`, read on 2026-12-25, nothing of the project in a request):

| Short name | Path | What was read |
|---|---|---|
| Developer tools page | `guide/safari/sfri20948/mac` | Develop menu, Safari Settings, Advanced, the checkbox |
| Advanced page | `guide/safari/ibrw1075/mac` | the checkbox as the pane lists it |
| Developer help | `guide/safari-developer/welcome/mac` | Web Inspector (English under every locale) |
| Apple silicon page | `116943` | Apple silicon |
| Camera page | `guide/mac-help/mchlp2980/mac` | Apple's word for built-in |

Each language read all five pages of its locale; Hindi also read `guide/mac-help/mh21245/mac`, because its Apple silicon page is in English.

| Language (locale) | Develop menu | Show features for web developers | Settings, Advanced | Apple silicon | Apple's built-in / used |
|---|---|---|---|---|---|
| ar (ar-ae) | التطوير | إظهار الميزات لمطوري الويب | الإعدادات، متقدم | Apple silicon | مضمنة / مدمج |
| he (he-il) | פיתוח | הצגת מאפיינים עבור מפתחי רשת | הגדרות, מתקדם | Apple Silicon | מובנית / מובנה |
| cs (cs-cz) | Vývojář | Zobrazovat funkce pro webové vývojáře | Nastavení, Pokročilé | čip Apple | zabudovaná / Vestavěný |
| da (da-dk) | Udvikler | Vis funktioner til webudviklere | Indstillinger, Avanceret | Apple Silicon | indbygget / Indbygget |
| de (de-de) | Entwickler | Funktionen für Web-Entwickler anzeigen | Einstellungen, Erweitert | Apple-Chip | integrierte / Integriert |
| el (el-gr) | Ανάπτυξη | Εμφάνιση δυνατοτήτων για προγραμματιστές Ιστού | Ρυθμίσεις, Προηγμένα | Apple Silicon | ενσωματωμένη / Ενσωματωμένο |
| es (es-es) | Desarrollo | Mostrar funciones para desarrolladores web | Ajustes, Avanzado | chip de Apple | integrada / Integrado |
| fr (fr-fr) | Développement | Afficher les fonctionnalités pour les développeurs web | Réglages, Avancés | puce Apple | (the camera sentence has no such word) / Intégré |
| hi (hi-in) | डेवलप | वेब डेवलपर के लिए फ़ीचर दिखाएँ | सेटिंग्ज़, एडवांस | Apple silicon | बिल्ट-इन / अंतर्निहित |
| id (id-id) | Kembangkan | Tampilkan fitur untuk pengembang web | Pengaturan, Lanjutan | Apple silicon | internal / Bawaan |
| it (it-it) | Sviluppo | Mostra le funzionalità per gli sviluppatori web | Impostazioni, Avanzate | processore Apple | integrata / Integrato |
| ja (ja-jp) | 開発 | ウェブデベロッパ用の機能を表示 | 設定、詳細 | Appleシリコン | 内蔵 / 内蔵 |

Web Inspector has no name of its own on Apple's pages in any of the twelve languages, so every file keeps "Web Inspector" in quotation marks. Safari's own app may show a translated name; the pages read here do not say it.

German developer tools page writes "Webentwickler" and Italian "Mostra funzionalità per sviluppatori web"; the Advanced pages' spellings are used.

## Same as English (translation-review.yml)

| Key (without `Portal.`) | Languages | Reason |
|---|---|---|
| `Enum.EngineType.WebKit` | all twelve | "WKWebView" is a product name |
| `WallpaperSettingPage.Engine.Architecture.Intel` | all twelve | "Intel" is a company name |
| `WallpaperSettingPage.Engine.Architecture.AppleSilicon` | ar, hi, id | Apple's own pages in these languages keep "Apple silicon" |

## Wording notes for a reviewer

- "Default Developer Tools" in the inspector note is the language's own label of that Sucrose setting (legacy file, without the colon).
- "Open Release Page" is the text each file already has for the Update window.
- The architecture sentence says "Macs with %{architecture}" in German, Spanish, French and Italian, because Apple's name there is a chip or processor and does not read alone after "for".
- Safari stays "Safari" in Arabic, as the plan says, although Apple's Arabic pages write "سفاري".

## What was run

- Both `<automated>` commands of the plan as written, exit 0 (`ok 16 keys in 6 languages` each); Task 1's ran before and after its commit. After the Greek edit Task 2's ran again (exit 0; Task 1's expects the Task 2 languages to be missing and no longer applies).
- `cargo test -p sucrose-portal -- i18n` (38 passed), `cargo test -p xtask -- localize` (37 passed, 1 ignored), `cargo xtask localize --review-check` (exit 0).
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` (exit 0), with another agent's uncommitted test files in the checkout.
- Not run: the Linux container (no code changed), `cargo test --workspace` (the orchestrator's gate), the Portal, anything on a Mac.
- `git ls-files --eol`: `i/lf w/lf` for all 13 files.

## Decisions Made

No entry in docs/DECISIONS.md: no decision id was taken. See `key-decisions` above.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Greek codec toast body: the pronoun did not agree with the player**
- **Found during:** Task 2, reading Task 1's texts again
- **Issue:** the second sentence took the wording of the engine fallback toast, whose pronoun refers to an engine; here it refers to the player.
- **Fix:** one word changed, Greek marks recorded again.
- **Files modified:** apps/sucrose-portal/locales/sucrose.el.yml, apps/sucrose-portal/translation-review.yml
- **Committed in:** `bc532351`

### Smaller differences

- "built-in" is not taken from Apple's pages where the language file's engine label differs (see the table).
- The plan's precondition "plans up to 06-48 executed" was lifted by the orchestrator: 06-48 waits at its CI checkpoint. It is not marked here.

---

**Total deviations:** 1 auto-fixed and the smaller differences.
**Impact on plan:** no scope added.

## Issues Encountered

- support.apple.com answered 429 several times; the pages were fetched again after pauses.

## Threat Flags

None. No new package, Cargo.lock untouched (T-06-SC); placeholders and control characters are checked by the verify commands (T-06-101).

## Known Stubs

None.

## User Setup Required

None.

## Names later plans rely on

No new name. `AWAITING_TRANSLATION` in xtask/src/localize.rs stays with its 16 keys until 06-50 translates the other twelve languages and removes it.

## Next

- 06-50: ko, ms, nb, nl, pl, pt, ro, ru, sv, tr, uk, zh. The same five Apple pages per locale give the names; the rate limit makes a pause of a few seconds between requests necessary.
- Not proven: no speaker has read the texts; the Portal was not started, so wrapping and button widths were not seen. No runner line proves either.

MAC-02 is not marked: 06-51 decides it.

---
*Phase: 06-m5-macos*
*Completed: 2026-12-25*

## Self-Check: PASSED

The SUMMARY file exists and the two task commits (291c345d, bc532351) are ancestors of HEAD.
