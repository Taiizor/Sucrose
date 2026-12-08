---
status: diagnosed
trigger: "cjk-ellipsis-cuts-early: In Chinese, Korean and Japanese a truncated text keeps as much text as fits, the same as other languages: the ellipsis appears only where the available width ends — UAT gap G-05-4."
created: 2026-12-08T14:12:26.530Z
updated: 2026-12-08T14:25:16.432Z
goal: find_root_cause_only
---

## Current Focus

bug_class: Bohrbug (deterministic)
hypothesis: CONFIRMED H2 — no defect in the cut. GPUI's single-line ellipsis (like the legacy WPF CharacterEllipsis) removes whole characters and keeps every one that fits with "…"; a full-width CJK character is 12 px (1 em at 12 px), about twice a Latin letter, so the space left before the box end is up to one CJK glyph (Korean up to a glyph plus a trimmed space) instead of up to one Latin letter.
test: done — probe on GPUI's real Windows text system, sweep of 301 widths, exact reproduction of all captured CJK cuts at the real 247 px box.
expecting: n/a
next_action: return ROOT CAUSE FOUND to the orchestrator (goal find_root_cause_only); the decision whether G-05-4 is closed as expected behaviour or a different look is wanted belongs to the maintainer.
reasoning_checkpoint:
  hypothesis: "The larger gap before '…' in zh/ko/ja is the granularity of whole-character truncation with 12 px full-width glyphs, not a mis-measured cut point."
  confirming_evidence:
    - "Isolated per-character widths == shaped advances (0.01 px) for every CJK sample; '…' 8.79 px in both."
    - "GPUI cut == longest fitting prefix at all 301 widths; at 247 px its strings equal the six captured CJK cuts, including ja Kintsugi keeping 金 with 0.02 px to spare."
  falsification_test: "A width where one more character plus '…' fits but GPUI drops it, or a captured cut that differs from the probe at 247 px. None found."
  fix_rationale: "Nothing to fix in the measure; any change would be a change of look (clip/fade without ellipsis, two-line clamp), a maintainer decision."
  blind_spots: "Only .SystemUIFont 12 px on this machine's DirectWrite (user locale fallback) was run; other fonts/locales, macOS/Linux text systems and the 16 px title line were not measured; the C# app was not run with a CJK UI."
  candidate_causes:
    - "code: GPUI truncation_range per-character sum (refuted by the probe)"
    - "environment: DirectWrite fallback font chosen differently alone vs in a line (refuted: same advances)"
    - "data: full-width glyph advance 1 em (confirmed as the source of the gap)"
  and_gate: "no — one property (glyph advance size) explains every measured gap; no second condition is needed."

## Symptoms

expected: A one-line text that is truncated with an ellipsis ("…") keeps as many characters as fit the available width in every language; the gap between the ellipsis and the container's end is no larger in Chinese, Korean or Japanese than in English or Turkish.
actual: Maintainer, verbatim: "her şey olması gerektiği gibi. sadece çince korece japonca gibi dillerde ... oluyor ya diğer dillere göre alan daha fazla boşken kesiliyor o kadar." = "everything is as it should be, only in languages like Chinese, Korean, Japanese the '…' cuts while there is more free space than in other languages, that's all."
errors: None reported.
reproduction: Test 4 in .planning/phases/05-m4-product-features/05-UAT.md. Captures of the Store page: zh target/uat-05-captures/cap-2026-12-08T13-45-50-609Z.png, ko cap-2026-12-08T13-46-00-337Z.png, ja cap-2026-12-08T13-46-05-196Z.png (card descriptions such as "一个活着的黏菌生物体：成千上万的隐形智…" in a ~270 px card; compare with English descriptions in the same column).
started: Discovered during UAT on 2026-12-08.

## Eliminated

- hypothesis: H1 — truncation_range sums per-character widths (each character laid out alone through DirectWrite fallback) that are larger than the advances the characters get in the shaped CJK line, or measures "…" in a different font than it is drawn in, so it cuts CJK early.
  evidence: The probe (target/cjk-ellipsis-probe/out-systemui.txt, out-247.txt) shows isolated widths equal to in-context advances to 0.01 px for every zh, ko and ja character tested, "…" 8.79 px alone and after CJK, and GPUI's cut equal to the longest fitting prefix at all 301 widths of the sweep; at the real 247 px box its strings equal the captured ones.
  timestamp: 2026-12-08T14:25:16.432Z

## Evidence

- timestamp: 2026-12-08T14:17:04.265Z
  checked: Store card text code, apps/sucrose-portal/src/library/card.rs:640-690 (title_strip, used by store/card.rs:203)
  found: The card description is div().w_full().text_size(px(12.)).truncate().child(own_direction(description)) inside a strip with px_3 (12 px each side) in a card with a 1 px border (store/card.rs:231). own_direction (theme.rs:492) wraps the text in LRE/RLE ... PDF. No Portal code measures or cuts the text; GPUI's .truncate() (styled.rs:139 -> text_ellipsis, ELLIPSIS = "…") does.
  implication: The cut point is decided inside gpui-pre (elements/text.rs layout -> LineWrapper::truncate_line / truncation_range), not by Sucrose code.

- timestamp: 2026-12-08T14:17:04.265Z
  checked: gpui-pre fork 9778a59 src/elements/text.rs:683-750 and src/text_system/line_wrapper.rs:236-353, 521-575; gpui-pre-windows 0.3.16 direct_write.rs:464-660
  found: For a single-line truncate, text.rs first shapes the whole text; if it does not fit, LineWrapper::truncation_range(TruncateFrom::End) walks graphemes summing per-character widths (width_for_char -> TextSystem::layout_width = DirectWrite layout of that one character alone, primary font + system fallback, cached per char), keeps truncate_ix while width + suffix_width < truncate_width, stops when width.floor() > truncate_width, then trim_truncation_end drops trailing whitespace / ASCII punctuation. suffix_width = width of "…" in the primary font. Granularity is one grapheme.
  implication: The cut can leave up to one grapheme advance (+ trimmed whitespace) free. A full-width CJK character is ~1 em = 12 px at 12 px, about twice a Latin letter, so the expected free space is roughly twice as large even when the algorithm is exact. Need measurement to tell granularity from a real mis-measure.

- timestamp: 2026-12-08T14:17:04.265Z
  checked: Captures zh/ko/ja (1936x1048, scale 1.0) decoded with a pure-Python PNG reader (scratchpad png.py/gaps.py); card borders at x=264,539,814,1089,1364,1639 (270 px boxes, 1 px border -> text box 244 px, right edge = left+257); description band = card bottom - 24 .. -8; threshold luminance 130
  found: Free space between the last lit pixel of a truncated description and the 244 px box's end. English truncated descriptions (same page, identical in all three captures): 5, 3, 3, 1, 1, 0, 3 px (mean 2.3). CJK: zh Mycelium 10 px, zh Kintsugi 10 px; ko Mycelium 9 px, ko Kintsugi 5 px; ja Mycelium 5 px, ja Kintsugi ~-1 px (white-paper background lights the band, unreliable). Visible zh text "一个活着的黏菌生物体：成千上万的隐形智…" = 19 Han/full-width chars (next would be 能); ko "…보이지 않는…" (next is a space then 에); ja "…見えないエ…" (next ー).
  implication: The CJK gap is real but below one full-width character (12 px) in every measured case; English gaps stay below one Latin letter. Consistent with grapheme-granular truncation; whether one more character would have fit must be checked with GPUI's real text system.

- timestamp: 2026-12-08T14:25:16.432Z
  checked: Phase 0 knowledge base (.planning/debug/knowledge-base.md, keyword scan for ellipsis/truncat/CJK/font/fallback)
  found: No entry about truncation or ellipsis; the only CJK hit is store-category-order-bytewise (collation), unrelated.
  implication: No known-pattern candidate. bug_class: Bohrbug (deterministic layout; same text and width give the same cut).

- timestamp: 2026-12-08T14:25:16.432Z
  checked: Probe crate target/cjk-ellipsis-probe/probe (own workspace, gpui-kit =0.13.0 + the D-059 gpui-pre patch, built into target/), run as target/debug/cjk-ellipsis-probe.exe ".SystemUIFont" <width>; output target/cjk-ellipsis-probe/out-systemui.txt (244 px) and out-247.txt (247 px). GPUI's real Windows DirectWrite text system, .SystemUIFont 12 px, texts wrapped LRE..PDF as own_direction does.
  found: (1) For every sample (en, zh, ko, ja descriptions of Mycelium Veins and Kintsugi, and "Diamond Eyes Aesthetic Portrait - Live Wallpaper") the sum of the isolated per-character widths that truncation_range adds up equals the shaped width of the whole line to 0.01 px, character by character (Han/Hangul 12.00 px, kana 7.2-10.7 px, Latin 2.6-10.3 px, LRE/PDF 0 px); the "…" is 8.79 px both alone and after CJK text (truncated zh line = 19 x 12 + 8.79 = 236.79 px). (2) Over a sweep of 301 widths (150..300 px, step 0.5) GPUI's LineWrapper::truncate_line returned the longest prefix whose shaped width plus "…" fits at every width for every CJK and English sample (0 under-fills; the en-de "under-fills" are only widths where the whole text fits and is not truncated). (3) Mean free space before the box end over the sweep: English 3.37 / 3.76 px (max 9.9), Chinese 5.95 (max 11.7), Japanese 4.91 / 5.35 (max 12.0), Korean 6.59 / 6.74 (max 15.3: a cut at a space drops the space with trim_truncation_end and the next 12 px syllable does not fit).
  implication: H1 is refuted: the per-character measure is exact for CJK and the suffix is measured as drawn. The cut keeps every character that fits.

- timestamp: 2026-12-08T14:25:16.432Z
  checked: The real box width. gpui-component root.rs:879 window.set_rem_size(theme.font_size), Portal themes/sucrose.json "font.size": 14, gpui-pre-macros styles.rs:959 px_3 = rems(0.75) -> 10.5 px padding, store card 270 px with a 1 px border (store/card.rs:231) -> description box 268 - 21 = 247 px. Glyph ink columns in the ja capture (scratchpad segs.py) against the probe's cell positions: Han ink centres sit a constant ~2.3 px left of cells computed from x = card+13, with no drift along the line (ja-mv and ja-kin).
  found: At 247 px the probe's cut strings are exactly the captured ones: zh "…隐形智…" (free 10.21 px) and "…熔金修复…" (10.21), ko "…보이지 않는…" (8.59) and "…흐르는…" (5.77), ja "…見えないエ…" (5.56) and "…流れる金…" (0.02, the only width class that keeps 金 is > 246.98 px), en "…Live Wallp…" (3.03). The same Mycelium card in an English Portal would show "…thousands of…" with 9.85 px free.
  implication: The model reproduces the screen exactly. The visibly larger empty space in Chinese, Korean and Japanese is the size of the unit that is cut, not a wrong measurement: a full-width glyph is 12 px (1 em), about twice an average Latin letter, so what is left before the box end ranges up to one full glyph (Korean up to a glyph plus a space).

- timestamp: 2026-12-08T14:25:16.432Z
  checked: Legacy store card src/Portal/Sucrose.Portal/Views/Controls/StoreCard.xaml:157-179 (and LibraryCard.xaml:183,197)
  found: Title (FontSize 16) and description (FontSize 12) TextBlocks use TextTrimming="CharacterEllipsis", TextWrapping="NoWrap".
  implication: The legacy app trims at whole characters too, so the same granularity applies there; the Rust card follows the legacy rule. (The C# app was not run with a CJK UI to compare pixels.)

## Resolution

root_cause: Not a defect in the cut point. The store card description (apps/sucrose-portal/src/library/card.rs title_strip, div().truncate()) is truncated by GPUI (gpui-pre src/elements/text.rs:710-750 -> text_system/line_wrapper.rs truncation_range), which removes whole graphemes and keeps every one that still fits together with the 8.79 px "…"; its per-character measure is exact for CJK (probe). A full-width Chinese/Japanese/Korean character is 12 px (1 em at the 12 px description size), about twice an average Latin letter, so the space left between "…" and the end of the 247 px box ranges from 0 up to one CJK glyph (Korean: up to a glyph plus the space trim_truncation_end drops), against up to one Latin letter in English or Turkish. Measured at 247 px: zh 10.21 / 10.21 px, ko 8.59 / 5.77, ja 5.56 / 0.02, en 3.03 (the same Mycelium card in English: 9.85); sweep means English 3.4-3.8 px, CJK 4.9-6.7 px. The legacy card trims the same way (WPF TextTrimming="CharacterEllipsis", src/Portal/Sucrose.Portal/Views/Controls/StoreCard.xaml:164,178).
fix: (diagnose only)
verification: (diagnose only)
files_changed: []
