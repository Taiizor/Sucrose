---
status: complete
phase: 05-m4-product-features
source: [05-01-SUMMARY.md, 05-02-SUMMARY.md, 05-03-SUMMARY.md, 05-04-SUMMARY.md, 05-05-SUMMARY.md, 05-06-SUMMARY.md, 05-07-SUMMARY.md, 05-08-SUMMARY.md, 05-09-SUMMARY.md, 05-10-SUMMARY.md, 05-11-SUMMARY.md, 05-12-SUMMARY.md, 05-13-SUMMARY.md, 05-14-SUMMARY.md, 05-15-SUMMARY.md, 05-16-SUMMARY.md, 05-17-SUMMARY.md, 05-18-SUMMARY.md, 05-19-SUMMARY.md, 05-20-SUMMARY.md, 05-21-SUMMARY.md, 05-22-SUMMARY.md, 05-23-SUMMARY.md, 05-24-SUMMARY.md, 05-25-SUMMARY.md, 05-26-SUMMARY.md, 05-27-SUMMARY.md, 05-28-SUMMARY.md, 05-29-SUMMARY.md, 05-30-SUMMARY.md, 05-31-SUMMARY.md, 05-32-SUMMARY.md, 05-33-SUMMARY.md]
started: 2026-12-08T13:20:59Z
updated: 2026-12-08T13:52:30.392Z
---

## Current Test

[testing complete]

## Tests

### 1. Store browsing in Turkish
expected: On the release build of HEAD with the Turkish UI (scratch target/uat-05, TelemetryData off), the Store tab opens and its first page shows cards with covers; a theme that carries Turkish texts shows its Turkish title and description; the category list follows Turkish alphabetical order (Ç right after C, Ş right after S, not after Z); resting the pointer on a card plays its preview; a one-word search shows matching themes; the page buttons move between pages; a right click on a card opens its menu with Report Theme and its flag icon; no error toast appears.
result: pass
evidence: "Service log 13:23:17Z store worker started, 13:23:18Z store index stage=Full source=Pattern fetched=true; 19 store preview ready=true lines; no install, no post line, no ERROR in the Portal or Service log. The Portal log shows no page-2 change during this test (paging was proven in test 2)."

### 2. Store memory comes back over three browsing rounds
expected: While the maintainer does three rounds of pages 1, 2, 3 and back to 1 under All, resting the pointer on one card per page until its preview plays, and then stays on page 1 with the pointer away from the cards: M1 (Portal, sampled every 500 ms, rounds split by the Portal's 'page shown' lines) gives a final value at most the first-page value + 48 MiB and a round 3 end at most the round 1 end x 1.05, for working set and private bytes; M4 (service) gives an average working set after 'store worker stopped' within 10 MB of its value before the Store tab was first opened.
result: pass
evidence: "M4 (target/measure/uat-05-m4-service-{before,after}.json, cargo xtask measure --side rust, 20 s each): service working set 22.46 MB before the Store tab was first opened, 28.61 MB after 'store worker stopped' (13:26:42Z): +6.15 MB, bound 10 MB, PASS. M1, first attempt (uat-05-m1-store-series.json): 2 rounds and few previews (the second round ran 3 -> 2 -> 1), so it was repeated. Second attempt (uat-05-m1b-store-series.json, 360 s every 500 ms, previews played 35 times, 4 rounds 13:33:53Z..13:34:58Z): working set first page 154.7, round ends 185 / 168 / 190 / 192, peak 207.5, final 155.3 MB; private first page 126.8, round ends 158 / 140 / 163 / 164, peak 179.8, final 127.2 MB; attribution within the cap. Final <= first page + 48 MiB holds, and round 3 end <= round 1 end x 1.05 holds (190 <= 194.3; 163 <= 165.9), for both metrics. PASS. The summary used a copy of the Portal log trimmed to the series and with pages=108 rewritten to pages=3 (target/measure/uat-05-m1b-portal-pages3.log), because split_rounds in xtask/src/measure.rs takes the 'pages' field as the last page, and under All the store has 108 pages."

### 3. Store page mirrors in Arabic and Hebrew
expected: After switching Application Language to Arabic and then to Hebrew, the Store page mirrors: the category sidebar sits at the right edge with its selection bar at the row's right edge, the card grid starts at the right, the header (tabs, search box) is mirrored, and a sentence that ends in a period shows the period at its left end; the agent's captures of both languages match an Edge dir="rtl" rendering of the same labels.
result: issue
reported: "aynalı görünümde evet ama bu tooltip var ya orada notka sağda görünüyor. ayrıca uzun açıklamalarda tek satır olarak görünüyor. halbuki belirli bir genişliğie ulaşınca multiline olsa iyi olur görünüş açısından. ingilizce (based) dilindeki açıklamalarda ... kesiliyor ya o da sağda görünüyor, bilmiyorum mantık doğru mu. arapça açıklamalarda ... solda görünüyor olması gerektiği gibi. ama tooltipte arapçada bile nokta sağda görünüyor"
severity: minor
hebrew: "Geçti" (asked again at 13:47Z: the first pass skipped Hebrew, there is no language applied code=he line before 13:49:31Z)
evidence: "Captures target/uat-05-captures/cap-2026-12-08T13-41-39-713Z.png and cap-...T13-43-11-103Z.png (Arabic Store page) and cap-...T13-49-54-125Z.png (Hebrew Store page): the sidebar is at the right edge, the tabs are at the right, the card grid starts at the right, the pagination runs 108 .. 1 from left to right, Arabic card descriptions end in '…' on the left and English ones end in '…' on the right."

### 4. Six more languages render on the Store page
expected: After switching Application Language to German, Russian, Japanese, Korean, Chinese and Hindi in turn, the Store page shows the header, tabs, category sidebar and status bar texts whole (no cut end, no ellipsis on a short label) and no empty boxes in place of letters; the agent captures each language.
result: issue
reported: "her şey olması gerektiği gibi. sadece çince korece japonca gibi dillerde ... oluyor ya diğer dillere göre alan daha fazla boşken kesiliyor o kadar."
severity: minor
evidence: "language applied de 13:44:28Z, ru 13:45:13Z, zh 13:45:42Z, ko 13:45:57Z, ja 13:46:04Z, hi 13:46:11Z, tr 13:46:23Z; Store page captures cap-...T13-45-50-609Z.png (zh), cap-...T13-46-00-337Z.png (ko, a one-line tooltip with a long Korean description is shown), cap-...T13-46-05-196Z.png (ja)."

## Notes

- Scope (maintainer's choice, 2026-12-08, "Kısa UAT (Önerilen)"): Phase 5 runs in rounds (05-CONTEXT D-01); Rounds A and B executed, phase verification waits for Round F. This session re-checks only the Round B requirements left to case 2 by 05-33 (STOR-01, STOR-02, STOR-03, UI-06; UI-06 also carries 05-18's R1). The other human checkpoints of the 33 SUMMARYs were run in the 05-18 and 05-33 maintainer checkpoints. Their defects were fixed in debug sessions store-category-order-bytewise (47a7c566), store-card-english-theme-text (4547b7eb), rtl-final-period-wrong-end (efe584f9), store-service-memory-margin (782edd6c, D-058) and rtl-wrapped-lines-reversed (06d482e6, D-059), and in quick task 261208-jwh (flag icon).
- 05-33 finding "two Search posts for one typed word": by code reading this matches the legacy app. The legacy SearchBox_TextChanged (src/Portal/Sucrose.Portal/Views/Windows/MainWindow.xaml.cs:275-297) waits 500 ms after each change and then posts the trimmed text when TelemetryData is on. The Rust header (apps/sucrose-portal/src/header.rs, DEBOUNCE 500 ms) does the same, so a pause longer than 500 ms inside a word sends one post per settled text in both apps. No test.
- Build: release of HEAD d9d0d6af (code at 06d482e6), `cargo build --release -p sucrose -p sucrose-portal` exit 0 on 2026-12-08.
- Commit-claim reconciliation: all 33 SUMMARYs are consistent (plan_head_before..plan_head_after equals the claimed commits, after is an ancestor of HEAD).
- Test 3 question answered in the report: in the Arabic UI an English description ends in '…' on the right. An English (fallback or store-data) text is drawn as its own left-to-right run (05-03 A2/B2), so it is cut at its own end, which is the right; an Arabic text is cut on the left. The maintainer asked whether this is right; it follows the 05-03 rule and is not recorded as a gap.
- Run: Rust service and Portal on target/uat-05 from 13:21:51Z to the end of the session; the C# app was closed at the gate ("Başla"); TelemetryData off, so no Download, Search or report post was sent; no card was installed.

## Summary

total: 4
passed: 2
issues: 2
pending: 0
skipped: 0
blocked: 0

## Gaps

- gap_id: G-05-3a
  truth: "In Arabic and Hebrew a tooltip's sentence shows its final period at the left end, like the Portal's other right-to-left texts since efe584f9 (theme::bidi_wrap)"
  status: failed
  reason: "User reported: ama tooltipte arapçada bile nokta sağda görünüyor (= but in the tooltip, even in Arabic, the period shows on the right)"
  severity: minor
  test: 3
  artifacts: []
  missing: []
- gap_id: G-05-3b
  truth: "A long tooltip text (for example a store card's description) wraps onto several lines at a maximum width instead of one long line"
  status: failed
  reason: "User reported: uzun açıklamalarda tek satır olarak görünüyor. halbuki belirli bir genişliğe ulaşınca multiline olsa iyi olur görünüş açısından (= long descriptions show on one line; it would look better if they wrapped after a certain width)"
  severity: cosmetic
  test: 3
  artifacts: []
  missing: []
- gap_id: G-05-4
  truth: "In Chinese, Korean and Japanese a truncated text keeps as much text as fits, the same as other languages: the ellipsis appears only where the available width ends"
  status: failed
  reason: "User reported: çince korece japonca gibi dillerde ... oluyor ya diğer dillere göre alan daha fazla boşken kesiliyor (= in Chinese, Korean and Japanese the '…' cuts the text while there is more free space than in other languages)"
  severity: minor
  test: 4
  artifacts: []
  missing: []
