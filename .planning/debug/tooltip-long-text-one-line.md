---
status: diagnosed
trigger: "tooltip-long-text-one-line: A long tooltip text (for example a store card's description) wraps onto several lines at a maximum width instead of one long line — UAT gap G-05-3b."
created: 2026-12-08T14:00:03.039Z
updated: 2026-12-08T14:10:58.966Z
---

## Current Focus

hypothesis: CONFIRMED. The store card description tooltip (and every other text tooltip of the Portal except the editor help icon) is built as Tooltip::new(text) with no max width; GPUI's native tooltip lays the view out at MinContent and a GPUI text element wraps only at a known or Definite width, so the text never gets a width and stays on one line at any length, wider than the window too. The legacy app wrapped every Portal tooltip at 260 px through WPF-UI 4.3.0's implicit ToolTip style, so this is a parity gap.
test: scratch probe target/tooltip-probe (outside the workspace; gpui-kit =0.13.0, gpui-pre 0.3.16 test-support, the D-059 patch, root Cargo.lock), out.txt: the trigger built as library/card.rs:668-671, hovered in a TestAppContext with the real Windows text system and with the test platform's
expecting: met: no max_w -> one line, width = the text's one-line width, independent of the window width; max_w(N) -> width N and several lines
next_action: return ROOT CAUSE FOUND (goal find_root_cause_only); no product code changed
bug_class: Bohrbug (deterministic: the same text gives the same layout on every hover)

reasoning_checkpoint:
  hypothesis: "A long store card description tooltip is one line because library/card.rs:671 builds Tooltip::new(tip) without .max_w(); gpui-component 0.13.0's Tooltip has no default width limit, GPUI's native tooltip is laid out at AvailableSpace::min_size() (window.rs:4529), and a GPUI text only wraps at a known/Definite width (text.rs:674-678), so nothing ever gives the text a width."
  confirming_evidence:
    - "capture cap-2026-12-08T13-46-00-337Z.png: the KO Kintsugi description tooltip is one line about 667 px, placed at the pointer + 1 px (native GPUI tooltip)"
    - "probe, real Windows text system: KO description, no max_w: box 764.0 x 28.5 (one line) in a 1900 px and in a 900 px window; EN x3: box 2892.0 x 28.5 in a 900 px window (one line, three times wider than the window)"
    - "probe, same texts with .max_w(px(280.)) / .max_w(px(260.)): box exactly 280.0 / 260.0 wide and 73.5 to 321.0 high (several lines); same pattern on the test platform's text system"
    - "code: Tooltip::new sets StyleRefinement::default(); only app/editor/controls.rs:808 adds .max_w(px(280.)) (04-UI-SPEC:446 'help text is a tooltip that wraps at 280 px')"
  falsification_test: "If the tooltip wrapped at the window width without max_w, or stayed one line with max_w, the hypothesis would be wrong. The probe shows neither: one line wider than a 900 px window without max_w, exactly max_w wide and multi-line with it."
  fix_rationale: "Giving the tooltip box a max width (legacy 260 px, the WPF-UI MaxWidth on the tooltip border, which like gpui-component's box includes padding and border) clamps the flex container, so the text child gets a definite width and wraps; this is the opt-in gpui-component's own test long_text_wraps_within_max_width uses."
  blind_spots: "The live Portal was not re-captured with a max width (no synthetic hover allowed); the probe uses gpui_kit::init's default theme font, not the Portal's installed theme (widths differ from the capture: 764 vs about 667 px, the one-line/several-lines outcome does not). The managed overlay path (Button/Checkbox/Switch .tooltip(text) through gpui-component's ComponentTooltip) was not measured; it also builds Tooltip::new(text) with no width and exposes no builder to add one. macOS/Linux text systems not run (the layout rule is GPUI's, not the platform's)."
  candidate_causes:
    - "code (Portal): every Tooltip::new(text) except controls.rs:808 has no .max_w() — CONFIRMED (root cause)"
    - "code (third-party, by design): gpui-component 0.13.0 Tooltip has no default max width; wrapping is opt-in through Styled::max_w — contributing, not a library bug"
    - "environment (framework): GPUI native tooltip laid out at MinContent; text wraps only at a definite width — contributing, fixed behaviour"
    - "spec/process: 03/05 UI-SPECs never set a tooltip width (only 04-UI-SPEC for the editor help); the legacy width came implicitly from WPF-UI's ControlsDictionary style, which the port did not list — why it was missed"
    - "data: long theme descriptions (store data) — the trigger only; ELIMINATED as a cause"
  and_gate: "yes: GPUI/gpui-component's no-limit default AND the Portal not setting a limit. Either alone is harmless (with a limit the text wraps; a library default limit would have wrapped it). Only the Portal side is under the project's control."

## Symptoms

expected: A tooltip with a long text (the store card's description tooltip is the case seen) wraps at a maximum width onto several lines, the way the legacy app's tooltip did if it did (check), so a long description does not run across the window as one line.
actual: Maintainer, verbatim: "uzun açıklamalarda tek satır olarak görünüyor. halbuki belirli bir genişliğe ulaşınca multiline olsa iyi olur görünüş açısından" = "long descriptions show on one line; it would look better if they became multi-line after a certain width". Capture: target/uat-05-captures/cap-2026-12-08T13-46-00-337Z.png shows a Korean store card description tooltip as one line about 660 px wide.
errors: None reported.
reproduction: Test 3 in .planning/phases/05-m4-product-features/05-UAT.md (Store page, hover a card description whose text is long).
started: Discovered during UAT on 2026-12-08.

## Eliminated

- hypothesis: The tooltip is limited by the window width and only looks one line because the window is wide.
  evidence: Probe (real Windows text system): with no max_w the box keeps its one-line width in a 900 px window (EN 974.0 px, EN x3 2892.0 px, both 28.5 px high, one line). GPUI's prepaint_tooltip (window.rs:4529-4548) lays out at MinContent and only moves the box left/up; it never narrows it.
  timestamp: 2026-12-08T14:10:58.966Z

- hypothesis: gpui-component's text element (Text::String) or a whitespace-nowrap style in the tooltip forces one line.
  evidence: Tooltip::render sets no whitespace rule (only render_tooltip's managed Switch transition sets whitespace_nowrap, while resizing between two tooltips of equal height; not this path); the probe with .max_w(px(280.)) wraps the same Text::String onto several lines (KO 280.0 x 73.5, EN 280.0 x 118.5).
  timestamp: 2026-12-08T14:10:58.966Z

- hypothesis: The store data is the problem (descriptions too long, or the store card passes a joined title + description).
  evidence: title_strip passes text.description alone (card.rs:668-671); the Kintsugi KO description is a normal 1-sentence text of 62 characters (target/uat-05/Cache/Store/Abstract/Kintsugi-1/SucroseInfo.json); the legacy card showed the same text and wrapped it.
  timestamp: 2026-12-08T14:10:58.966Z

## Evidence

- timestamp: 2026-12-08T14:04:37.780Z
  checked: Knowledge base (.planning/debug/knowledge-base.md) for tooltip / wrap / max width
  found: No entry on tooltip width or wrapping. Nearest: rtl-wrapped-lines-reversed (GPUI wrap of RTL lines; KB pattern: GPUI tests run on the test platform's text system unless a real text system is passed) and the open sibling session rtl-tooltip-period-wrong-end (tooltips get plain text; gpui-component Tooltip::render sets no alignment/direction; "the help tooltip already has max_w(280)").
  implication: No known-pattern candidate; the sibling session already located every tooltip call site.

- timestamp: 2026-12-08T14:04:37.780Z
  checked: Capture target/uat-05-captures/cap-2026-12-08T13-46-00-337Z.png (Korean UI, Store page, 1936 x 1048)
  found: The tooltip of the 킨츠기 (Kintsugi) card description is one line from x about 893 to 1560 (about 667 px), its top-left just below and right of where the pointer rests on the description line (x 825..1065, y about 415), i.e. placed at the pointer + 1 px as GPUI's native tooltip places it (window.rs:4531-4532), not centered under the trigger as gpui-component's managed overlay would.
  implication: Symptom directly observed; the native GPUI tooltip path is the one in use.

- timestamp: 2026-12-08T14:04:37.780Z
  checked: apps/sucrose-portal/src/library/card.rs:640-673 title_strip; store/card.rs:201-204
  found: The store card (render_store_card -> title_strip(&text.title, text.description.as_ref(), Some(index))) gives the title line and the description line each a tooltip: line.id(("store-card-description", index)).tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx)) (card.rs:668-671; title card.rs:652-654). No .max_w() or any style on the Tooltip. The .tooltip() is GPUI's native StatefulInteractiveElement::tooltip (gpui-pre div.rs:1728), reached through use gpui_kit::* (card.rs:8); gpui-component's ManagedTooltipExt is pub(crate) and not used here.
  implication: The tooltip view is laid out with whatever width its content asks for.

- timestamp: 2026-12-08T14:04:37.780Z
  checked: gpui-component 0.13.0 src/tooltip.rs (Tooltip::new, Render for Tooltip) in the Cargo registry
  found: Tooltip::new(text) sets style: StyleRefinement::default(); render: div().child(BaseTooltip::new("tooltip-popup").h_flex().font_family(..).m_3().bg(popover).border_1().shadow_md().rounded(radius).py_0p5().px_2().text_sm().gap_3().refine_style(&self.style).child(div().min_w_0().overflow_hidden().child(text))). No max width, no whitespace rule. The crate's own test long_text_wraps_within_max_width builds Tooltip::new(text).max_w(px(200.)) and asserts width == 200 and height > 2 x one line.
  implication: Wrapping is opt-in per tooltip through .max_w(); the default tooltip has no width limit.

- timestamp: 2026-12-08T14:04:37.780Z
  checked: gpui-pre (D-059 fork rev 9778a59) src/window.rs:4515-4532 prepaint_tooltip; src/elements/text.rs:674-681; src/taffy.rs:1092-1096
  found: The native tooltip is laid out with element.layout_as_root(AvailableSpace::min_size(), ..) = MinContent x MinContent, then placed at mouse_position + (1, 1) and only moved left/up when it overflows; text.rs: wrap_width = known_dimensions.width or a Definite available width, else None (no wrapping); so a text measured under MinContent/MaxContent with no width constraint is one line (docs/GPUI.md:111 also records that a GPUI text reports its one-line width as its smallest size).
  implication: Without a max width on the tooltip container, nothing ever gives the text a width, so it stays on one line however long it is (not even the window width limits it). With max_w on the container, the flex item gets a definite width and the text wraps.

- timestamp: 2026-12-08T14:04:37.780Z
  checked: Every Tooltip::new in apps/sucrose-portal/src (rg; also in the sibling session's evidence)
  found: Only app/editor/controls.rs:808 (properties editor help icon) sets a width: Tooltip::new(help.clone()).max_w(px(280.)). All others (store card title/description card.rs:654/671, Display Preferences row display.rs:1200, sidebar category sidebar.rs:236, status bar memory/quote status_bar.rs:233/244, settings select value row.rs:427, option reason row.rs:449, library path general.rs:1122, argument values arguments.rs:474/491, user agent other.rs:338, disabled card reason card.rs:430, etc.) and every component .tooltip(text) (Button/Checkbox/Switch via ComponentTooltip -> Tooltip::new(text), gpui-component tooltip.rs ComponentTooltip::apply) have no max width. controls.rs:841 checkbox.tooltip(help) (theme help text) has none either.
  implication: The one-line behaviour is not specific to the store card: any long tooltip text in the Portal (quote, select value, path, theme help on a checkbox) is one line. Only the editor help icon wraps (at 280 px).

- timestamp: 2026-12-08T14:04:37.780Z
  checked: Legacy store and library card description tooltip: src/Portal/Sucrose.Portal/Views/Controls/StoreCard.xaml.cs:492-503, LibraryCard.xaml.cs:87-98, StoreCard.xaml:168-179, LibraryCard.xaml:187-198; App.xaml:12; Directory.Packages.props:4; WPF-UI 4.3.0 src/Wpf.Ui/Controls/ToolTip/ToolTip.xaml (GitHub lepoco/wpfui tag 4.3.0)
  found: Both legacy cards set ThemeTitle.ToolTip = new ToolTip { Content = ThemeTitle.Text } and ThemeDescription.ToolTip = new ToolTip { Content = ThemeDescription.Text } (StoreCard.xaml.cs:492-503, LibraryCard.xaml.cs:87-98); no style, MaxWidth or wrapping set in code or XAML. The Portal merges <ui:ControlsDictionary /> (App.xaml:12), WPF-UI pinned 4.3.0 (Directory.Packages.props:4; NuGet cache wpf-ui/4.3.0), whose implicit ToolTip style (ToolTip.xaml:67, BasedOn DefaultToolTipStyle) sets MaxWidth 260 (:14, bound to the border at :35), FontSize 12 (:17), LineHeight 16 (:19), TextAlignment Justify (:20), Padding 8 (:36) + ContentPresenter Margin 4 (:51), and TextWrapping WrapWithOverflow for the TextBlock a string content gets (:56). No Portal XAML overrides the ToolTip style (rg "x:Type ToolTip" / TargetType="ToolTip" in src: none). The 4.3.0 DLL holds the string WrapWithOverflow (grep -c on lib/net10.0-windows7.0/Wpf.Ui.dll: 5).
  implication: PARITY GAP, not new behaviour: every legacy Portal tooltip with a string content (the card title and description included) wrapped at 260 px outer width (about 236 px of text after 2 x (8 + 4) padding, 1 px borders aside) at 12 px / 16 px line height, justified. The Rust tooltip is one line at text_sm with no limit.

- timestamp: 2026-12-08T14:10:58.966Z
  checked: Scratch GPUI probe target/tooltip-probe (own workspace under target/, not in the Sucrose workspace; Cargo.toml: gpui-kit =0.13.0, dev gpui-pre =0.3.16 test-support, [patch.crates-io] gpui-pre = the D-059 fork rev 9778a594; Cargo.lock copied from the root; src/lib.rs). A 240 x 16 px description line with .id(("store-card-description", 0)).tooltip(move |window, cx| Tooltip::new(tip.clone())[.max_w(px(N))].bg(marker).build(window, cx)), as library/card.rs:668-671, in a gpui_kit::base::Root window; pointer moved onto it, clock advanced 1 s, frame drawn, the marker quad read with window.painted_quads(). Two runs: TestAppContext::build_with_text_system(current_platform(false).text_system()) (real DirectWrite) and the test platform's text system. Output target/tooltip-probe/out.txt (cargo test --manifest-path target/tooltip-probe/Cargo.toml -- --nocapture --test-threads=1, exit 0).
  found: |
    Real Windows text system (one-line box height 28.5):
      EN Kintsugi  no max_w, window 1900: 974.0 x 28.5 | window 900: 974.0 x 28.5 | max_w 280: 280.0 x 118.5 | max_w 260: 260.0 x 118.5
      KO Kintsugi  no max_w, window 1900: 764.0 x 28.5 | window 900: 764.0 x 28.5 | max_w 280: 280.0 x 73.5  | max_w 260: 260.0 x 96.0
      AR Kintsugi  no max_w, window 1900: 631.0 x 28.5 | window 900: 631.0 x 28.5 | max_w 280: 280.0 x 73.5  | max_w 260: 260.0 x 73.5
      EN x 3       no max_w, window 1900: 2892.0 x 28.5 | window 900: 2892.0 x 28.5 | max_w 280: 280.0 x 298.5 | max_w 260: 260.0 x 321.0
    Test platform text system: the same pattern (no max_w one line, e.g. EN x 3 3840.0 x 28.5 in a 900 px window; max_w N gives width N and several lines).
  implication: Reproduces the symptom without the Portal (one line, as wide as the text, wider than the window when the text is long) and proves the mechanism and the fix lever: the tooltip wraps exactly when its box has a max width.

- timestamp: 2026-12-08T14:10:58.966Z
  checked: Legacy properties editor (Sucrose.Property) and the Rust editor help tooltip; 04-UI-SPEC.md:446; 05-UI-SPEC.md:232
  found: Sucrose.Property also merges <ui:ControlsDictionary /> (src/Project/Sucrose.Property/App.xaml:13), so its help tooltips wrapped at 260 px too; the Rust editor help icon uses .max_w(px(280.)) as 04-UI-SPEC:446 asked ("help text is a tooltip that wraps at 280 px"). 05-UI-SPEC:232 says card title and description are "Single line with an ellipsis and a tooltip" and sets no width for the tooltip; no 03/05 UI-SPEC sets a tooltip width.
  implication: The width rule exists only for the editor help (280, a small deviation from legacy 260). The general tooltip width was never specified, because the legacy limit was an implicit WPF-UI default.

- timestamp: 2026-12-08T14:10:58.966Z
  checked: Relation to the sibling session rtl-tooltip-period-wrong-end (read only, not re-investigated)
  found: That root cause is the bidi content of the string (plain text without the RLE...PDF embedding, DirectWrite LTR paragraph); this one is the box width. A max width changes only where lines break, not bidi levels, so it does not move an Arabic tooltip's period. Both sit at the same call sites (card.rs:654/671, display.rs:1200, controls.rs:808/841, sidebar.rs:236, ...), and once tooltips wrap, gpui-component's Tooltip (no text alignment, no direction) draws the lines of a wrapped Arabic or Hebrew tooltip flush left, which the sibling session already flagged as "relevant only to a wrapped tooltip".
  implication: The same fix does NOT cover the period issue; both are best fixed together in one Portal text-tooltip helper (max width + own_direction/composed_line embedding + right alignment for RTL text).

- timestamp: 2026-12-08T14:10:58.966Z
  checked: Component tooltips (gpui-component 0.13.0 button.rs:424, checkbox.rs:74, switch.rs:121; tooltip.rs ComponentTooltip::apply)
  found: Button/Checkbox/Switch .tooltip(text) store a SharedString and build Tooltip::new(text) through the managed overlay (no max width, no public builder or style hook; Button also has tooltip_with_action only). The Portal uses these for header buttons (short labels) and for the editor checkbox help (controls.rs:841, theme-authored help text, can be long).
  implication: A fix must reach controls.rs:841 differently (e.g. a wrapper element with its own .id().tooltip(builder)), or accept that component tooltips with short labels need no limit. Not measured on the managed path.

## Resolution

root_cause: "Code (Portal) + framework default, AND-gate: the Portal builds the store card description tooltip, and every other text tooltip except the properties editor help icon, as gpui_kit::component::tooltip::Tooltip::new(text) with no max width (apps/sucrose-portal/src/library/card.rs:668-671 for the store description, card.rs:652-654 for the title; store/card.rs:203 turns them on). gpui-component 0.13.0's Tooltip has no default width limit (StyleRefinement::default(); wrapping is opt-in through .max_w(), as its own test long_text_wraps_within_max_width does), GPUI's native tooltip (StatefulInteractiveElement::tooltip, the path the Portal uses) is laid out with AvailableSpace::min_size() (gpui-pre window.rs:4529), and a GPUI text wraps only at a known or Definite width (elements/text.rs:674-678). So the text never receives a width and is drawn on one line as wide as the text, even wider than the window (probe with the real Windows text system: KO Kintsugi description 764 px x one line, three English descriptions 2892 px in a 900 px window; with .max_w(px(260.)) the same tooltip is 260 px wide and several lines high). Parity gap: the legacy Portal wrapped every string tooltip, the store and library card title and description tooltips included (StoreCard.xaml.cs:492-503, LibraryCard.xaml.cs:87-98: new ToolTip { Content = text }), through WPF-UI 4.3.0's implicit ToolTip style merged by App.xaml:12 (ToolTip.xaml:14 MaxWidth 260 on the tooltip border, :56 TextWrapping WrapWithOverflow, :17 FontSize 12, :19 LineHeight 16, :20 TextAlignment Justify). The UI-SPECs never carried that implicit width into the port (only 04-UI-SPEC:446 set 280 px for the editor help)."
fix:
verification:
files_changed: []
