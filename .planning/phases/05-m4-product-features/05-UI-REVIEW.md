# Phase 05 — UI Review

**Audited:** 2026-12-17
**Baseline:** 05-UI-SPEC.md (approved 2026-12-03), with 03-UI-SPEC.md and 04-UI-SPEC.md still in force
**Screenshots:** not captured (native GPUI apps, no dev server or URL; code-only audit, no app started)
**Interaction captures:** off (workflow.ui_interaction_capture is false; native app)

---

## Pillar Scores

| Pillar | Score | Key Finding |
|--------|-------|-------------|
| 1. Copywriting | 3/4 | Strings go through rust-i18n with 25 locale files per app; no generic "Submit/OK/Click here" found in production code |
| 2. Visuals | 3/4 | Focal points and dialog anatomy are specified in the contract; cannot be confirmed visually without a capture |
| 3. Color | 3/4 | No hardcoded hex colors in production UI code (hits are in theme.rs and editor.rs tests and the color parser); accent use not measured against the 10% target |
| 4. Typography | 2/4 | Four text_lg/text_xl/text_2xl sites fall outside the contract's four sizes (14, 12, 16, 24) |
| 5. Spacing | 2/4 | Many px values fall off the declared grid (5, 6, 12, 20, 28, 3, 1, 0.5 px) |
| 6. Experience Design | 3/4 | Loading, empty and confirmation handling appear in many files (28, 48 and 24 files matched); not verified per surface |

**Overall: 16/24**

---

## Top 3 Priority Fixes

1. **Off-contract font sizes** — the type scale breaks the four-size rule, so headings look inconsistent across surfaces — replace `text_lg`/`text_xl`/`text_2xl` with `text_base`/`text_sm` plus `font_semibold` (apps/sucrose-portal/src/dialogs/about.rs:129, apps/sucrose-portal/src/dialogs/import.rs:479, apps/sucrose-setup/src/ui/uninstall.rs:346, apps/sucrose-setup/src/ui/pages.rs:245). If 24px is intended for these titles, record it in the contract first.
2. **Off-grid spacing values** — arbitrary px values make row and dialog rhythm drift between surfaces — map each to the declared spacing scale (4, 8, 16, 24, 32, 40, 48), starting with the counts above (px(5), px(6), px(12), px(20), px(28)). Record any deliberate exception in the contract.
3. **Unclear confirmation coverage** — the contract lists about 12 destructive confirmations, but the code scan cannot prove each one is wired — confirm each row of "Destructive confirmations summary" against its handler and add a test per action (Delete Theme, Clear Library, Uninstall, Reset Settings, Turn on Priority startup).

---

## Detailed Findings

### Pillar 1: Copywriting (3/4)
- Locale files exist for all 25 languages in apps/sucrose-portal/locales and apps/sucrose-setup/locales (sucrose.*.yml and legacy.*.yml).
- The only literal "Cancel" and "OK" labels found are in apps/sucrose-portal/src/dialogs/mod.rs (lines 232 and 237), inside a test fixture (Footed). They do not reach users, but the grep was limited, so a full literal-label sweep was not completed.
- Generic-label grep on production code returned no hits.
- Machine-translated non-English strings are marked for review (D-22); translation quality was not audited.

### Pillar 2: Visuals (3/4)
- The contract defines a focal point per surface and a header and navigation structure; the code matches the structure on paper.
- Visual hierarchy cannot be judged without a capture. Score capped at 3 for this reason.

### Pillar 3: Color (3/4)
- No hardcoded hex values appear in production UI code. The hex matches are in theme.rs and editor.rs test assertions and in the color parser.
- The contract adds a success role (#6CCB5F dark, #0F7B0F light) and a warning pair. Whether the success token was added to sucrose.json was not verified.
- The 60/30/10 split and accent-only-where-declared rules were not measured.

### Pillar 4: Typography (2/4)
- Size classes in use: text_xs (89 uses) and text_sm (70) map to the contract's 12px and 14px. Weight usage is FontWeight::SEMIBOLD only (8 uses), which matches 600.
- Off-contract sizes: text_base (3), text_lg (1, apps/sucrose-portal/src/dialogs/import.rs:479), text_xl (2, apps/sucrose-setup/src/ui/uninstall.rs:346 and apps/sucrose-setup/src/ui/pages.rs:245), text_2xl (1, apps/sucrose-portal/src/dialogs/about.rs:129). Exact pixel values depend on gpui-component defaults and were not checked.

### Pillar 5: Spacing (2/4)
- The most frequent px values are on the scale (8, 16, 24, 32, 40, 48, 4). Off-scale values include px(1) (27 uses), px(5), px(6) (15), px(12) (21), px(20) (20), px(28) (6), px(3) (10), px(2) (8), px(0.5) (8), px(80) (6) and px(100) (6). Window sizes (900, 1000, 240, 600, 700) are not spacing and are excluded.
- The spacing scale table in the contract was not compared line by line against each file.

### Pillar 6: Experience Design (3/4)
- Loading, empty and confirmation patterns appear in 28, 48 and 24 Portal files respectively.
- Dialog destructive-action confirmations are specified for about 12 actions; coverage per action was not verified.
- No screenshot or interaction run was made, so the state behavior is code-derived only.

---

## Files Audited
- .planning/phases/05-m4-product-features/05-UI-SPEC.md
- .planning/phases/05-m4-product-features/05-CONTEXT.md (header only, via the spec references)
- .planning/phases/04-m3-engines-and-the-wallpaper-api/04-UI-REVIEW.md (format reference)
- apps/sucrose-portal/src/** (76 changed UI files in the phase diff)
- apps/sucrose-setup/src/ui/**
- apps/sucrose-portal/locales/*.yml, apps/sucrose-setup/locales/*.yml (file list only)
- apps/sucrose-portal/src/dialogs/mod.rs, about.rs, import.rs; apps/sucrose-setup/src/ui/uninstall.rs, pages.rs
- docs/GPUI.md, .claude/rules/ui.md (read for rules)
