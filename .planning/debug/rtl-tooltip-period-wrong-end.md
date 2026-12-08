---
status: diagnosed
trigger: "rtl-tooltip-period-wrong-end: In Arabic and Hebrew a tooltip's sentence shows its final period at the left end, like the Portal's other right-to-left texts since efe584f9 (theme::bidi_wrap) — UAT gap G-05-3a."
created: 2026-12-08T13:53:57.964Z
updated: 2026-12-08T13:59:05.976Z
---

## Current Focus

hypothesis: CONFIRMED. The store card description tooltip (and the title tooltip) hands the PLAIN theme text to gpui-component's Tooltip, without the RLE...PDF embedding theme::own_direction gives the same text on the card line. GPUI on Windows lays every text out in a left-to-right DirectWrite paragraph (no SetReadingDirection, docs/GPUI.md limit 2), so the final period of an unembedded Arabic sentence resolves to level 0 and is drawn at the right end. The plain tooltip text is a deliberate rule ("Tooltips, accessible names and search keep the plain text", theme.rs:487-491, docs/GPUI.md:93, RP-5 41aed805) that was not revisited when efe584f9 showed that only embedded text is drawn correctly.
test: DirectWrite probe (target/rtl-probe/dwprobe, IDWriteTextLayout default LTR reading direction, HitTestTextPosition) on the real Arabic store descriptions, plain (what the tooltip gets) vs RLE..PDF (what the card line gets)
expecting: plain -> period level 0 at the right end; RLE..PDF -> level 1 at the left end
next_action: return ROOT CAUSE FOUND (goal find_root_cause_only); no product code changed
bug_class: Bohrbug (deterministic: the same text gives the same bidi levels on every hover)
known_pattern_candidate: "rtl-final-period-wrong-end — DirectWrite LTR paragraph puts the final period of an unembedded RTL sentence at the right end" (same mechanism, new call sites: tooltips that bypass bidi_wrap)

reasoning_checkpoint:
  hypothesis: "The period of an Arabic store description tooltip sits at the right end because library/card.rs title_strip passes description.clone() (plain, no bidi control) to Tooltip::new, and DirectWrite resolves the unembedded sentence in GPUI's left-to-right paragraph, giving the final period level 0 (the right end)."
  confirming_evidence:
    - "code: library/card.rs:667-671 tip = description.clone(); Tooltip::new(tip.clone()) while the card line itself is .child(own_direction(description)) (card.rs:666); store/card.rs:203 calls title_strip(.., Some(index)); the description is display_description(..) from SucroseInfo.json (store/mod.rs:1343, sucrose-core library.rs:349), no control added"
    - "code: gpui-component 0.13.0 tooltip.rs Tooltip::render -> TooltipContext::Text(text) -> Text::String(value).into_any_element() (text/compat.rs:508-513): a plain SharedString text element, the same GPUI/DirectWrite path as the card line"
    - "measured: dwprobe on the AR description of the store theme Kintsugi: plain -> period level 0 at x 870.4 of letters [0, 870.4] (RIGHT); RLE..PDF -> period level 1 at x 0 (LEFT)"
    - "measured: dwprobe on the AR description of Bing Wallpaper (has the Latin word Bing): plain -> period at the RIGHT and the first letter at x 698 of 812 (sentence parts in LTR order around Bing); RLE..PDF -> period at x 0, first letter at x 810 (right end)"
    - "maintainer: the card line (own_direction, embedded) shows its end on the left; the tooltip of the same description shows the period on the right"
  falsification_test: "If the tooltip string already carried U+202B...U+202C (or if plain and RLE..PDF gave the same levels in DirectWrite), the hypothesis would be wrong. Neither holds: the code passes the plain SharedString, and the probe gives level 0 vs level 1."
  fix_rationale: "Embedding the tooltip text the way its drawn line is embedded (own_direction / composed_line) gives the final period level 1 inside an RTL embedding, the left end, as efe584f9 did for every other drawn text. Accessible names, search and the clipboard keep the plain text; only the drawn tooltip changes."
  blind_spots: "The store card tooltip itself was not hovered in a live Portal (a tooltip needs a real hover; no synthetic input allowed). The probe is DirectWrite without GPUI, but the KB recurrence guard rtl_the_windows_text_system_draws_a_sentence_from_the_right_with_its_period_at_the_left showed GPUI's real Windows layout_line gives the same positions (x 303.4) as the probe. The properties-editor help tooltips were classified from code only (no theme with Arabic or Hebrew help text was examined). macOS/Linux text systems not run."
  candidate_causes:
    - "code: tooltip text built without bidi_wrap (own_direction/composed_line) — CONFIRMED"
    - "environment: DirectWrite via gpui-pre-windows lays out every line in an LTR paragraph (no SetReadingDirection) — contributing, known (limit 2), not fixable in the Portal"
    - "code (third-party): gpui-component Tooltip container is not RTL (no text alignment, no direction) — ELIMINATED as the cause of the period position"
    - "data: the store description carries stray bidi controls or is the English fallback — ELIMINATED (the AR text in SucroseInfo.json is plain Arabic; probe levels show no control)"
  and_gate: "yes: an LTR paragraph (environment) AND an unembedded RTL sentence (code) together. Either alone is harmless: embedded text in the LTR paragraph is drawn right (card line), and DirectWrite itself would place the period right in an RTL paragraph. Only the code side is under the Portal's control."

## Symptoms

expected: In the Arabic UI (General.Culture AR, release build of HEAD d9d0d6af), a tooltip whose text is an Arabic sentence ending in a period draws the period at the sentence's end, which is the LEFT end, exactly as the Portal's card descriptions and settings texts do since fix efe584f9 (theme::bidi_wrap writes RLE/LRE ... PDF embeddings because DirectWrite ignores the isolates U+2066..U+2069; debug session .planning/debug/resolved/rtl-final-period-wrong-end.md).
actual: Maintainer, verbatim: "aynalı görünümde evet ama bu tooltip var ya orada nokta sağda görünüyor ... arapça açıklamalarda ... solda görünüyor olması gerektiği gibi. ama tooltipte arapçada bile nokta sağda görünüyor" = "mirroring yes, but in the tooltip the period shows on the right ... in Arabic descriptions the '…' is on the left as it should be, but in the tooltip, even in Arabic, the period is on the right". Seen on the Store page (hovering a store card's description shows the full description as a tooltip).
errors: None reported (no ERROR line in the Portal log).
reproduction: Test 3 in .planning/phases/05-m4-product-features/05-UAT.md. Scratch data target/uat-05 (store cache present), Arabic chosen live in Settings > General > Application Language, Store tab, hover a card whose description is Arabic.
started: Discovered during UAT on 2026-12-08. Related earlier fixes: efe584f9 (bidi_wrap embeddings), 06d482e6 (wrapped RTL lines through the gpui-pre fork, D-059).

## Eliminated

- hypothesis: The tooltip container (gpui-component Tooltip) lays its text out left to right and that moves the period.
  evidence: gpui-component 0.13.0 src/tooltip.rs Tooltip::render sets no text alignment and no direction (grep for rtl/TextAlign in gpui-component and gpui-base tooltip.rs: none), and GPUI has no layout direction at all; but container alignment only moves a whole line inside its box (a one-line tooltip box shrinks to its line, so it is invisible). The order of glyphs inside the line, and so the side of the period, comes from DirectWrite's bidi levels, which the probe shows depend only on the embedding. The container is LTR-aligned (relevant only to a wrapped tooltip), but it is not the cause.
  timestamp: 2026-12-08T13:59:05.976Z

- hypothesis: The store description data carries bidi controls or is not Arabic.
  evidence: target/uat-05/Cache/Store/Abstract/Kintsugi-1/SucroseInfo.json Localization.AR.Description is plain Arabic ending in "."; display_description (crates/sucrose-core/src/library.rs:349) returns it unchanged; the probe's plain level string has one level per character and no control.
  timestamp: 2026-12-08T13:59:05.976Z

## Evidence

- timestamp: 2026-12-08T13:59:05.976Z
  checked: Knowledge base (.planning/debug/knowledge-base.md)
  found: Knowledge base match on [right-to-left, Arabic, final period on the right, DirectWrite, bidi_wrap, own_direction] -> rtl-final-period-wrong-end. Root cause was: DirectWrite (gpui-pre-windows, LTR paragraph, no SetReadingDirection) ignores the isolates, so each RTL sentence was resolved in a plain LTR paragraph and the final period got level 0 (right end). Fix was: efe584f9 bidi_wrap writes RLE/LRE...PDF. Why not caught: rtl_ tests checked code points, not layout. Recurrence guard: theme::tests::rtl_the_windows_text_system_draws_a_sentence_from_the_right_with_its_period_at_the_left; KB pattern "a bidi control is proven only by the levels the target text system produces".
  implication: Same mechanism expected for any drawn text that does NOT go through bidi_wrap: a plain RTL sentence behaves like the isolate-wrapped one did (the probe showed plain == RLI..PDI).

- timestamp: 2026-12-08T13:59:05.976Z
  checked: Every tooltip call site in apps/sucrose-portal/src (grep tooltip(/Tooltip::new) and the source of each text
  found: |
    Plain theme or composed text (no embedding):
    - library/card.rs:649-654 store card TITLE tooltip: tip = title.clone() (line drawn with own_direction(title), card.rs:648)
    - library/card.rs:667-671 store card DESCRIPTION tooltip: tip = description.clone() (line drawn with own_direction(description), card.rs:666) — the reported one; store/card.rs:203 calls title_strip(&text.title, text.description.as_ref(), Some(index)); the library card passes None (no tooltip)
    - dialogs/display.rs:1195-1200 Display Preferences row tooltip: format!("{name}: {}", detail.tooltip) — a composed line not passed through i18n::composed_line, with the theme title plain (RowDetail.tooltip, display.rs:1373-1401; the test display_row_detail_keeps_the_theme_title_plain_for_the_tooltip... encodes the plain form)
    - app/editor/controls.rs:808 (help icon, max_w 280) and :841 (checkbox tooltip): help_of -> text_of -> localized(properties, culture, text), theme-authored help text, plain
    - store/sidebar.rs:226-236 category tooltip: item.plain = tr_plain(key) (no embedding) or the raw category key
    Embedded in RTL (tr / tr_with / tr_count_with / composed_line / isolated_value), not affected:
    - header.rs (Back, Settings, Search, Light/Dark, Premium, Display, More, Library, Store), status_bar.rs:233 memory tooltip (test rtl_every_line_of_the_tooltip_is_one_run_with_its_size_isolated) and :244 quote (tr), library/card.rs:430 DisabledReason::tooltip (tr/tr_with/use_with -> composed_line), :519 VersionTip, :549 Customize, :598 "+N" badge (tr_count_with), store/card.rs:265 DetailsMissing, :341 incompatible, :373 More, :457 install (tr/tr_with), app/editor.rs:827/838/849 and controls.rs:908/918 (tr), settings/arguments.rs:491/554, other.rs:307, general.rs:1304 (tr), settings/row.rs:427 select value (Choice titles from tr; suffix via composed_line) and :449 option reason
    Plain but left-to-right content (correct in an LTR paragraph): settings/arguments.rs:474 argument values, other.rs:338 user agent, general.rs:1122 library path, row.rs host/screen names
  implication: The defect is not "all tooltips": it is the tooltips whose text is a theme text or a hand-composed line that skips bidi_wrap. The store card description is the visible case; the Display Preferences row tooltip is a second visible case (parts order).

- timestamp: 2026-12-08T13:59:05.976Z
  checked: theme.rs:487-494 (own_direction doc), docs/GPUI.md:93, 05-03-SUMMARY RP-5 (git log -S → 41aed805), 05-23-SUMMARY T-05-47
  found: The rule "Tooltips, accessible names and search keep the plain text" was written in 41aed805 (RP-5) and repeated in T-05-47 and docs/GPUI.md:93. It groups the drawn tooltip with non-drawn uses (accessible names, search, clipboard via tr_plain).
  implication: The plain tooltip text is by design, not an oversight at one call site; the design assumed a tooltip is not a drawn text, but GPUI draws it with the same DirectWrite LTR paragraph. efe584f9 fixed every bidi_wrap user; the plain tooltips never used bidi_wrap, so they kept the pre-fix behaviour.

- timestamp: 2026-12-08T13:59:05.976Z
  checked: gpui-component 0.13.0 src/tooltip.rs (Tooltip::render) and src/text/compat.rs:469-513 (Text), gpui-base 0.13.0 src/tooltip.rs, gpui-component root.rs:122-123
  found: Tooltip::new(text) stores TooltipContext::Text(Text::String(SharedString)); render puts it in BaseTooltip::new("tooltip-popup").h_flex()...child(div().min_w_0().overflow_hidden().child(text)); Text::String renders value.into_any_element() (a plain GPUI text element). No text alignment, no direction, no bidi handling. The overlay is rendered by gpui-component's Root (TooltipOverlay::render_with(tooltip_renderer())), outside the Portal view tree, so no Portal text_start/row mirroring reaches it.
  implication: The tooltip draws exactly the string it is given through GPUI's text system; whatever embedding is (not) in the string decides the period's side. The container is not RTL-aligned: a wrapped tooltip (help max_w 280, a description longer than the window) would have its lines flush left — a separate, secondary presentation point.

- timestamp: 2026-12-08T13:59:05.976Z
  checked: DirectWrite probe target/rtl-probe/dwprobe/target/release/dwprobe.exe (from rtl-final-period-wrong-end; IDWriteTextLayout with the default LTR reading direction as gpui-pre-windows, Segoe UI 20 px, HitTestTextPosition per UTF-16 position) on the Arabic description of the store theme Kintsugi (target/uat-05/Cache/Store/Abstract/Kintsugi-1/SucroseInfo.json, Localization.AR.Description), input file in the session scratchpad
  found: plain (what the tooltip gets): period level 0 at x 870.4 of letters [0, 870.4] -> RIGHT end. RLE..PDF (what own_direction gives the card line): period level 1 at x 0 -> LEFT end. RLI..PDI and FSI..PDI = plain (isolates ignored, as before).
  implication: Direct observation of the reported symptom's mechanism on the exact data: the tooltip's plain string puts the period at the right end; the embedded string of the card line puts it at the left.

- timestamp: 2026-12-08T13:59:05.976Z
  checked: Same probe on the Arabic description of Bing Wallpaper (contains the Latin word "Bing"): "يمكنك استخدامه لتحية كل يوم بخلفية جميلة. في هذا المظهر، يمكنك عرض خلفية شاشة Bing اليومية."
  found: plain: period at the RIGHT (x 812.3) and the first letter at x 698 of 812 (not the right end), "Bing" at level 0, i.e. the sentence stands in parts in LTR order around the Latin word; RLE..PDF: period at x 0, first letter at x 810 (right end), "Bing" level 2.
  implication: A store description tooltip with a Latin word is wrong in two ways (period and part order), the same two effects rtl-final-period-wrong-end saw with "Sucrose".

- timestamp: 2026-12-08T13:59:05.976Z
  checked: Same probe on the Display Preferences row tooltip as display.rs builds it in Arabic: tr_with Monitor (RLE "الشاشة " LRE 1 PDF " (" LRE DISPLAY1 PDF ")" PDF) + ": " + tr_with Resolution (RLE LRE 1920 PDF " × " LRE 1080 PDF PDF) + ", " + plain title ("Rain" and "كينتسوغي")
  found: plain (as built): ": " and ", " (and the Latin title) at level 0 between the embedded runs, so the parts stand in LTR order: monitor name at the LEFT, title at the right end. Wrapped once more as RLE..PDF (i18n::composed_line): every part at level >= 1 (": " 1, title 2 or 1), so the line reads from the right.
  implication: The Display Preferences row tooltip is a second affected tooltip (part order, no final period); it needs composed_line plus own_direction/isolated_value for the title.

- timestamp: 2026-12-08T13:59:05.976Z
  checked: Category names in legacy/sucrose ar.yml and he.yml (any Latin letter, digit or punctuation inside); store AR titles (Kintsugi "كينتسوغي", Bing "خلفيات بنج")
  found: No Arabic category name holds a digit, Latin word or punctuation; the Hebrew ones that are not Hebrew are wholly English (Anime, Bard, Minimalist, Pixel Art, Retro). The sampled AR titles are Arabic letters only.
  implication: The sidebar category tooltip and the store title tooltip are unembedded too but show no visible defect with today's texts (a pure-RTL or pure-LTR run in an LTR paragraph is ordered correctly; only final punctuation, digits or mixed scripts expose it). Same class, low visibility.

## Resolution

root_cause: "AND-gate (code + environment): the store card's tooltips are built from the PLAIN theme text — apps/sucrose-portal/src/library/card.rs title_strip, tip = description.clone() / title.clone() passed to gpui_kit::component::tooltip::Tooltip::new (card.rs:649-654, 667-671; store/card.rs:203 passes tips = Some(index)) — while the card line itself draws theme::own_direction(text), the RLE...PDF embedding of efe584f9. gpui-component's Tooltip renders the string as a plain GPUI text element (Text::String), and gpui-pre-windows lays every line out with DirectWrite in a left-to-right paragraph (no SetReadingDirection, docs/GPUI.md limit 2), so the unembedded Arabic sentence's final period resolves to bidi level 0 and is drawn at the right end (measured: Kintsugi AR description, period x 870.4 = right end plain vs x 0 embedded; a Latin word such as 'Bing' also splits the sentence into parts in LTR order). The plain tooltip text is a deliberate rule ('Tooltips, accessible names and search keep the plain text', theme.rs:487-491, docs/GPUI.md:93, RP-5 41aed805, T-05-47) that efe584f9 did not revisit. Same class, also affected: the Display Preferences row tooltip (dialogs/display.rs:1195-1200, format!('{name}: {}') with no composed_line and the theme title plain: parts in LTR order, measured), the properties-editor help tooltips (app/editor/controls.rs:808, :841, theme help text plain; from code), and, without a visible defect today, the store sidebar category tooltip (store/sidebar.rs:226-236, tr_plain). Every tooltip built from tr/tr_with/tr_count_with/composed_line is embedded and correct. The tooltip container itself is not laid out RTL (no text alignment/direction in gpui-component 0.13.0 tooltip.rs), which is not the cause of the period but would left-align the lines of a wrapped tooltip."
fix:
verification:
files_changed: []
