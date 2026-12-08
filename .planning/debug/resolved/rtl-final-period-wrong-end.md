---
status: resolved
trigger: "RTL nokta yeri: Arapça ve İbranicede cümle sonu noktası yanlış uçta (sağda) çiziliyor; yön yalıtım karakterleri işlemiyor (GPUI.md sınır 2, A2 başarısız). (Round B checkpoint 05-33, U3/A2 and B6)"
created: 2026-12-07T23:34:47.316Z
updated: 2026-12-08T01:21:04.394Z
goal: find_and_fix
---

## Current Focus

hypothesis: CONFIRMED and fixed (commit efe584f9) - DirectWrite ignores the UAX#9 isolates; theme::bidi_wrap now writes embeddings (RLE/LRE ... PDF), which DirectWrite honours
test: maintainer glance at the release Portal's General page in Arabic (optionally Hebrew): which end of the description lines the period sits at - DONE, answer "Solda" (on the left)
expecting: the period at the LEFT end of each description line (e.g. the line under "لغة التطبيق"); the Startup row's two lines in reverse order are the separate open limit 8, not part of this check
next_action: none - the maintainer confirmed the fix on 2026-12-08 ("Solda" = "On the left", Arabic Portal, General page); session archived to .planning/debug/resolved/; limit 8 (wrapped RTL text in reverse line order) stays open as a separate finding
bug_class: Bohrbug (deterministic)
reasoning_checkpoint:
  hypothesis: "The period sits at the right end because DirectWrite (IDWriteTextLayout, LTR reading direction, as gpui-pre-windows lays out every line) does not implement the UAX#9 isolates U+2066..U+2069 that bidi_wrap adds, so the period resolves to paragraph level 0 (N1/N2 between R and eos=L)."
  confirming_evidence:
    - "dwprobe: plain and RLI..PDI give identical bidi levels for all 8 sentences; period level 0 at the right end (e.g. ar x=303.4 of letters [0,303.4])"
    - "dwprobe: RLE..PDF gives the period level 1 at x=0 (left end) in all 8 sentences, and orders the parts around 'Sucrose' right-to-left"
    - "baseline captures show the period at the right and the Startup row parts in LTR order, exactly as the probe's RLI rows predict"
  falsification_test: "After switching to RLE..PDF, a PrintWindow capture of the release Portal (ar, he) still shows the period at the right end of the first General description line -> hypothesis wrong (GPUI would then be reordering runs itself)"
  fix_rationale: "The Portal cannot set DirectWrite's reading direction (GPUI does not expose it); embeddings are the only direction hint in the string that DirectWrite honours, and they give the same levels the isolates were meant to give (sentence level 1, LTR values level 2), so the cause (an unhonoured control) is removed, not masked"
  blind_spots: "macOS (CoreText) and Linux (cosmic-text/unicode-bidi) not run - both implement embeddings, so the switch should be neutral there; embeddings do not isolate the neutrals next to a value the way isolates do (outer N1 sees the embedding's sos/eos), checked only for the patterns used (value at end before a period, value mid-sentence); the first-strong pick is std-only (first letter, RTL ranges), not the full Bidi_Class table; wrapped multi-line RTL text has its own GPUI wrap-order limit"
  candidate_causes:
    - "code (Portal): wrong control characters for this text system (isolates) - CONFIRMED"
    - "code (GPUI): run placement/reordering in DrawGlyphRun or paint_line - eliminated by the probe: DirectWrite itself gives the period level 0"
    - "environment: DirectWrite version on this Windows build lacks isolate support - the same fact seen from the OS side; Windows is the target, so the Portal must not depend on isolates"
    - "data: isolates missing from the drawn string - eliminated: tr()/isolate_sentence wrap with U+2067..U+2069 (code + tests)"
  and_gate: "no - one condition suffices: DirectWrite ignores the isolates in an LTR paragraph; GPUI's lack of SetReadingDirection is the context that made isolates necessary, not a second independent cause"
tdd_checkpoint: null

## Session Loop

goal: find_and_fix
tdd_mode: false
tdd_phase: none
resume_count: 1
awaiting: none
question: none
last_next_action: wait for the maintainer's answer (left/right); on "left" archive the session

## Symptoms

expected: In an Arabic or Hebrew Portal, a right-to-left sentence that ends with a period shows the period at the LEFT end of the line (the end of the sentence), as the Edge reference with dir="rtl" does (target/round-b-captures/a2-reference.png). Assumption A2 of docs/GPUI.md (limit 2): the direction isolates the Portal adds are honoured by the text system on screen.
actual: 05-33 U3 (A2) FAILED: captures target/round-b-captures/a2-general-ar.png and a2-general-he.png show the period of the first General page description line at the RIGHT end (the start of the sentence) in both languages, against the Edge reference. Maintainer, B6 (verbatim): "noktalar sağ tarafta görünüyor." (= "the periods appear on the right side"); also b6-general-ar.png / b6-general-he.png. The maintainer cannot read Arabic or Hebrew and cannot confirm letter shapes or order.
errors: None.
reproduction: Release Portal with UI language ar or he (scratch data), General settings page; compare with the Edge headless reference (dir=rtl, Segoe UI 20 px, the same four General page sentences per language) used by 05-33 Task 1 (see 05-33-SUMMARY.md 'A2 (U3)' and the 05-21 capture method). The isolate helpers live in apps/sucrose-portal/src/theme.rs (`bidi_wrap`, `own_direction`).
started: Measured for the first time in 05-33 (2026-12-07, HEAD 410a4d4d); 05-21 captures were cited earlier. docs/GPUI.md limit 2 names the contingency: replace the isolates with the embeddings U+202B/U+202A ... U+202C in `bidi_wrap`. Never confirmed to work.

## Eliminated

- hypothesis: H2 - DirectWrite honours the isolates but GPUI's glyph-run placement (DrawGlyphRun / push_run / paint_line) puts the period run at the wrong place
  evidence: dwprobe reads DirectWrite's own bidi levels with no GPUI code: the period inside RLI..PDI already has level 0 and x at the right end
  timestamp: 2026-12-08T00:58:31.482Z

- hypothesis: H3 - the drawn General page string carries no isolates (description rendered outside tr)
  evidence: i18n::tr -> isolate_sentence -> bidi_wrap(Run::Rtl) in RTL; the probe shows the isolates would not change the levels anyway (plain == RLI..PDI)
  timestamp: 2026-12-08T00:58:31.482Z

## Evidence

- timestamp: 2026-12-08T00:54:25.983Z
  checked: gpui-pre-windows 0.3.16 src/direct_write.rs layout_line_without_separators (lines ~558-700)
  found: each line is laid out with CreateTextFormat + CreateTextLayout(text, format, INFINITY, INFINITY); no SetReadingDirection, no IDWriteTextAnalyzer call of its own; DrawGlyphRun places glyphs by glyphrun.bidiLevel (odd = leftwards from the origin) and runs are put in visual order
  implication: the direction of each run on screen is exactly what DirectWrite's own bidi analysis resolves for an LTR paragraph; the Portal can only influence it through the characters of the string

- timestamp: 2026-12-08T00:54:25.983Z
  checked: apps/sucrose-portal/src/i18n.rs tr / isolate_sentence / composed_line / isolated_value and theme.rs bidi_wrap
  found: in RTL, tr() returns U+2067 + text + U+2069 (U+2066 for an English fallback); values get U+2068..U+2069; the isolates are the only direction hint the drawn string carries
  implication: if DirectWrite honoured RLI, the period (inside the isolate, sos=eos=R by UAX#9 X10) resolves to level 1 and is drawn at the left end; the observed right-end period means the period got level 0, as in a plain LTR paragraph with no isolate at all (N1/N2: between R and eos=L -> embedding level 0)

- timestamp: 2026-12-08T00:58:31.482Z
  checked: DirectWrite probe target/rtl-probe/dwprobe (windows 0.62.2, IDWriteFactory::CreateTextLayout with a default TextFormat = LTR reading direction, Segoe UI 20 px, HitTestTextPosition per UTF-16 position; output target/rtl-probe/dwprobe-out.txt), the four General page sentences in ar and he, 7 wrappings each
  found: plain and RLI..PDI and FSI..PDI give IDENTICAL bidi levels (RLI and PDI get level 0 like neutrals; the final period level 0, drawn at the RIGHT end, x=303.4 of [0,303.4] for ar ApplicationLanguage, 432.2 for he). RLE..PDF gives the period level 1 at x=0 (LEFT end) in all 8 sentences; in the sentences with the Latin word "Sucrose", RLI..PDI leaves "Sucrose" at level 0 and the first Arabic/Hebrew word near the LEFT (ar Startup first letter x=35 of 618), i.e. the sentence parts stand in LTR order, while RLE..PDF puts "Sucrose" at level 2 and the first letter at the right end (x=616 of 622). "RLE RLI..PDI PDF" equals RLE..PDF (the isolates are simply ignored). LRE..PDF on English-direction text gives level 2 (correct LTR run).
  implication: H1 CONFIRMED at the DirectWrite level: this Windows' DirectWrite text layout does not implement UAX#9 isolates; embeddings are honoured. The isolates also scramble the word order of every RTL sentence that holds a Latin word, a second symptom of the same cause

- timestamp: 2026-12-08T00:58:31.482Z
  checked: baseline crops target/round-b-probe/a2-general-ar-crop-168.png, a2-general-he-crop-168.png and full captures a2-general-ar.png / -he.png (Read, enlarged)
  found: period at the right end of the first description line in both; in the Startup row (composed line with "Sucrose") the Arabic and Hebrew sentence parts stand in left-to-right order around "Sucrose" (e.g. ar line ends "... تطبيق Sucrose يحتاج" at the far right, the first word of the sentence after the Latin word)
  implication: matches the probe exactly (same levels as the probe's RLI..PDI rows)

- timestamp: 2026-12-08T00:58:31.482Z
  checked: gpui-pre 0.3.16 text_system/line_layout.rs compute_wrap_boundaries and line.rs paint_line
  found: a wrapped line is laid out once as one line and cut by glyph x from the LEFT (glyphs in visual order); the first painted line is the visual-left part
  implication: SEPARATE limit (not this bug): a right-to-left text that wraps shows its END on the first line (the visual left of one long RTL line). Independent of isolates vs embeddings (pure Arabic text is level 1 in both). Out of scope; record in docs/GPUI.md and report as a new finding

- timestamp: 2026-12-08T00:58:31.482Z
  checked: legacy src/Library/Sucrose.Resources/Helper/Resources.cs IsRightToLeftText; docs/DECISIONS.md, 05-UI-SPEC.md line 218, docs/FEATURES.md UI-06 row
  found: legacy flips a theme text to RTL when ANY char is in U+0590..U+08FF; Rust uses first-strong (FSI) by UI-SPEC/FEATURES; no D-entry mandates isolates (UI-SPEC says "(Unicode isolates)" as the means, GPUI.md limit 2 already names the embedding contingency)
  implication: switching bidi_wrap to embeddings is the pre-recorded contingency, not a new decision; FirstStrong needs the Portal to pick RLE or LRE itself (no embedding equivalent of FSI) - can be done with std (first letter, RTL ranges incl. the legacy U+0590..U+08FF) without a new dependency
- timestamp: 2026-12-08T01:06:17.783Z
  checked: scratch classcheck (target/rtl-probe/classcheck, unicode-bidi 0.3.18 Bidi_Class table, scratch only) against the std-only first-letter rule (is_alphabetic + RTL ranges U+0590..U+08FF, U+FB1D..U+FDFF, U+FE70..U+FEFE, U+10800..U+10FFF, U+1E800..U+1EFFF)
  found: 160,254 alphabetic code points; 159,252 agree with Bidi_Class; 0 get the opposite direction; 1,002 are alphabetic but not strong (923 NSM, 79 ON) and count as a letter here where UAX #9 skips them; strong RTL punctuation that is not alphabetic (e.g. U+061F) is skipped here
  implication: FirstStrong via RLE/LRE needs no new dependency; the only differences are texts that start with a combining mark or RTL punctuation before a Latin letter

- timestamp: 2026-12-08T01:06:17.783Z
  checked: fix applied (theme::bidi_wrap -> RLE/LRE ... PDF, FirstStrong by first letter); cargo test -p sucrose-portal (686 passed, 0 failed, target/rtl-portal-test.log); release build; PrintWindow captures target/rtl-check-captures/general-ar-after.png and general-he-after.png (scratch data target/rtl-check-ar/-he copied from collation-check, Culture AR/HE, telemetry false; log "language applied code=ar/he direction=Rtl"; 0 ERROR/panic lines); enlarged crops crop-ar-line1.png, crop-he-line1.png vs crop-ref-ar-line1.png, crop-ref-he-line1.png, and crop-ar-notify.png / crop-he-notify.png vs the reference
  found: ar "حدّد اللغة التي تريد عرض التطبيق بها." and he "בחר את השפה שבה ברצונך להציג את האפליקציה." now end with the period at the LEFT, right after the last word, as in the Edge reference; the NotifyIcon sentences with "Sucrose" ("...علبة النظام. سيواصل Sucrose العمل بصورة خفيّة." / "נראות מגש המערכת. Sucrose ימשיך לפעול בסתר.") match the reference word for word in order, period at the left; the checkbox label with Sucrose also reads in RTL order now
  implication: fix verified on the real Portal in both languages at letter level

- timestamp: 2026-12-08T01:06:17.783Z
  checked: crops crop-ar-startup.png / crop-he-startup.png (the Startup description, the only General text that wraps to two lines)
  found: within each line the order is right, but the FIRST words of the sentence ("يحتاج Sucrose إلى العمل" / "על מנת להפעיל את הטפט,") are on the SECOND line, the rest with the final period on the first
  implication: the separate GPUI wrap limit predicted from compute_wrap_boundaries (a wrapped RTL line is cut from the visual left): pre-existing and independent of this fix; recorded as a new finding, not fixed here (needs a GPUI change or Portal-side line splitting)
- timestamp: 2026-12-08T01:14:55.893Z
  checked: new test theme::tests::rtl_the_windows_text_system_draws_a_sentence_from_the_right_with_its_period_at_the_left (GPUI's real Windows text system via gpui_kit::platform::current_platform(false), Segoe UI 20 px, the 4 General sentences x ar/he as tr returns them); mutant at the fix site (bidi_wrap writing RLI/LRI ... PDI again)
  found: passes with the fix; with the mutant it FAILS ("ar ...ApplicationLanguage.Description: the period at 303.41797px is not left of every letter [291.7 ... 0]"), same x as the dwprobe; restoring the fix passes again
  implication: the regression test kills the revert-to-isolates mutant and reproduces the original symptom at the GPUI layout level

- timestamp: 2026-12-08T01:14:55.893Z
  checked: gates after the docs edits: cargo fmt --all --check (clean), cargo clippy --workspace --all-targets -D warnings (clean), cargo test --workspace --no-fail-fast > target/rtl-final-period-wrong-end-test.log (84 binaries, 3379 passed, 0 failed, no FAILED/panicked line)
  found: all green
  implication: no adjacent regression

- timestamp: 2026-12-08T01:21:04.394Z
  checked: maintainer glance (05-33 follow-up, orchestrator run 2026-12-08) at the release Portal of efe584f9 in Arabic: SUCROSE_DATA_DIR=target/rtl-check-ar (Culture AR, TelemetryData false, Library.Selected gif-anim), SUCROSE_LOG=info, Portal started with the GeneralSetting argument at about 01:16:17Z and starting the service itself (sucrose-portal.exe 27612, six sucrose.exe: service 25840 plus renderer/CEF children); question: on the General page, the grey description line under the first title, at which end does the period sit
  found: answer "Solda" = "On the left" (the period at the left end of the line, next to the last word); Portal log "language applied code=ar direction=Rtl source=settings" at 01:16:21Z; 0 ERROR/panicked lines in CefRenderer-0.log, Portal.2026-12-08.log, Renderer-0.2026-12-08.log, Service.2026-12-08.log; 0 "post sent" / "store install" lines in the service log; stopped with taskkill /IM sucrose-portal.exe /F and taskkill /IM sucrose.exe /F, no Sucrose process left; Hebrew not run by the maintainer (optional; covered by the machine crops crop-he-line1.png / crop-he-notify.png against the Edge reference)
  implication: the fix is confirmed on the real screen by the maintainer (Arabic) - the falsification test of the reasoning checkpoint (period still at the right after the switch to embeddings) did not happen; session resolved. Limit 8 (a wrapped RTL text shows its lines in reverse order) is a separate open finding

## Resolution

root_cause: DirectWrite's text layout, which gpui-pre-windows 0.3.16 uses for every line with the default left-to-right reading direction (no SetReadingDirection), ignores the UAX #9 isolates (U+2066..U+2069) that theme::bidi_wrap put around every right-to-left sentence, value and theme title. Each RTL sentence was therefore resolved in a plain LTR paragraph: the final period got level 0 and was drawn at the right end, and a Latin word ("Sucrose") split a sentence into parts standing in LTR order.
fix: theme::bidi_wrap writes Unicode embeddings instead of isolates: Run::Rtl -> U+202B (RLE), Run::Ltr -> U+202A (LRE), closed by U+202C (PDF); Run::FirstStrong (no embedding equivalent of FSI) picks RLE or LRE by the text's first letter (std only: char::is_alphabetic and the right-to-left script ranges, U+0590..U+08FF as the legacy IsRightToLeftText plus presentation forms and the supplementary RTL blocks); tests that spelled the isolate code points now spell the embeddings; doc comments say embeddings
verification:
  target_test: { result: pass, tests: [theme::tests::rtl_the_windows_text_system_draws_a_sentence_from_the_right_with_its_period_at_the_left, theme_bidi_wrap_isolates_a_run_of_each_kind, theme_a_first_strong_run_takes_the_direction_of_its_first_letter, the updated rtl_ code-point tests] }
  mutation_check: { result: pass, reason_if_skipped: "no Stryker for Rust; manual mutant seeded at the fix site instead", mutant_killed: "bidi_wrap writing the isolates again -> the DirectWrite test fails with the period at x 303.4 (right end)" }
  no_op_deletion: { result: pass, deletion_justified_by_rca: n/a, note: "replacement of the control characters plus a first-letter direction pick; nothing removed or short-circuited" }
  adjacent_tests: { result: pass, suites_run: ["cargo test --workspace --no-fail-fast: 84 binaries, 3379 passed, 0 failed", "cargo clippy --workspace --all-targets -D warnings", "cargo fmt --all --check"] }
  revert_and_reconfirm: { result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, note: "unit level: reverted bidi_wrap -> real DirectWrite layout puts the period at the right end (test fails); reapplied -> passes. Screen level: 05-33 captures at HEAD 410a4d4d (isolates) show the period at the right; target/rtl-check-captures/general-ar-after.png and -he.png (embeddings) show it at the left, letter-level crops vs the Edge reference" }
  guardrail_verdict: accepted
  human_verification: { result: pass, date: 2026-12-08, answer: "Solda (On the left)", scope: "Arabic release Portal of efe584f9, General page, first description line; Hebrew by the machine crops only" }
  screen_proof: "release build, scratch target/rtl-check-ar and -he (Culture AR/HE, telemetry false), --no-focus, PrintWindow; crops crop-ar-line1/he-line1 (period left, after the last word, as crop-ref-*), crop-ar-notify/he-notify (Sucrose sentences in reference order)"
oracle_type: derived (Edge headless reference rendering of the same sentences with dir=rtl, UAX #9 reference behaviour) plus DirectWrite bidi levels read with HitTestTextPosition
files_changed: [apps/sucrose-portal/src/theme.rs, apps/sucrose-portal/src/i18n.rs, apps/sucrose-portal/src/status_bar.rs, apps/sucrose-portal/src/dialogs/about.rs, apps/sucrose-portal/src/dialogs/display.rs, apps/sucrose-portal/src/library/card.rs, apps/sucrose-portal/src/settings/general.rs, apps/sucrose-portal/src/settings/row.rs, apps/sucrose-portal/src/settings/wallpaper.rs, docs/GPUI.md, docs/FEATURES.md]
commit: efe584f9
