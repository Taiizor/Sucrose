---
status: diagnosed
trigger: "portal-backdrop-no-visible-effect: With the Dark theme and the Acrylic backdrop setting, the Portal window shows the blurred Acrylic backdrop, and changing the backdrop setting changes what the window shows."
created: 2026-11-24T22:59:51.265Z
updated: 2026-11-24T23:08:01.631Z
goal: find_root_cause_only
symptoms_prefilled: true
---

## Current Focus

bug_class: Bohrbug (deterministic: every start, every backdrop value, identical pixels)
hypothesis: CONFIRMED - gpui-component's WindowState root plugin paints the whole Root surface with the opaque theme background (tokens.background = #202020 in Sucrose Dark, #F3F3F3 in Light) beneath the Portal view, so the correctly requested DWM backdrop is fully covered whatever the setting is.
test: done (probe: root fill vs cleared root, real screen grabs)
expecting: n/a
next_action: return ROOT CAUSE FOUND to the orchestrator (goal: find_root_cause_only); no source edits

reasoning_checkpoint:
  hypothesis: "The backdrop has no visible effect because gpui-component's root plugin (WindowState::style, gpui-component-0.10.0/src/root.rs l.729-742) fills the full-window Root surface with the opaque tokens.background under the Portal's content; the Portal only lowers the alpha of its own inner page div (theme::page_alpha 0.78), which blends #202020 over #202020, so Acrylic, Mica, Tabbed and None all produce the same pixels."
  confirming_evidence:
    - "Source: Root::render runs plugin.style() on div#root (size_full) and gpui-component's style refines .bg(cx.theme().tokens.background); tokens.background = colors.background = \"#202020\" (alpha 1) from themes/sucrose.json"
    - "Probe on the maintainer's machine, same gpui-kit/gpui-pre versions and open_window path: with the root fill all four backdrop values give identical flat pixels (std 0, 1 color); clearing only Root's background makes Acrylic blurred and see-through (std 1.7 at tint 0.78, 8.1 at tint 0) and Mica/Tabbed/None distinguishable"
  falsification_test: "If clearing the Root background left Acrylic flat (std 0, same mean as Opaque), the root fill would not be the cause. Observed the opposite."
  fix_rationale: "Make the layer under the Portal view transparent while a backdrop is active (e.g. Root style background transparent via gpui_kit::base::Root::update, which is refined after the plugin style), keeping an opaque fill when the backdrop is None; this removes the occluder instead of tuning the tint."
  blind_spots: "The real Portal binary was not re-run with a patched root (diagnose-only; no source edits); Mica/Tabbed were only observed on an inactive probe window (DWM fallback color), not on an active one; Light theme not probed (same code path)."
  candidate_causes:
    - "code (app/library seam): opaque root fill from gpui-component under the Portal view - CONFIRMED"
    - "code (library): gpui-pre-windows backdrop not drawn in the client area - REFUTED by probe"
    - "environment: DirectComposition disabled - REFUTED by log and probe"
    - "config/data: setting not reaching the window - REFUTED by log"
  and_gate: "no - the single occluding fill is sufficient: removing only it makes the backdrop visible on the same machine and library versions."

## Symptoms

expected: On the maintainer's Windows 11 machine the release Portal with ThemeMode Dark and Backdrop Acrylic shows a blurred, see-through window background (what is behind the window shows through, blurred); switching Backdrop between Acrylic, Mica, Tabbed and None in Settings visibly changes the window background at once.
actual: User reported (Turkish, verbatim): "backdrop etkisiz. hiç bir şey değişmedi" = "the backdrop has no effect. nothing changed at all" (step 2 of test 5; theme toggle, background image, header, Help/About and the tray hint steps passed).
errors: None in the UI. Portal.2026-11-24.log logs "backdrop applied backdrop=Acrylic supported=true appearance=Blurred" at every start, and at 22:25:52-58Z the maintainer cycled the setting: Tabbed -> MicaAltBackdrop, Mica -> MicaBackdrop, None -> Opaque, Tabbed, Acrylic. The Portal believes each value is applied, yet the window looks the same for all of them.
reproduction: UAT test 5. Release build of commit 718081ed (target/release). Real settings: ThemeMode Dark, Backdrop Acrylic, BackgroundImage false, BackgroundOpacity 55. Windows 10.0.26300.9974. GPU: Intel UHD Graphics, Direct3D 11.1.
started: Since plan 03-17 shipped the backdrop; its e2e check only logged "backdrop applied" and saved a capture, never compared by eye. Discovered in UAT 2026-11-25.

## Eliminated

- hypothesis: H2 - GPUI's Windows backend never makes the backdrop visible in the client area (attribute not reaching DWM, missing DwmExtendFrameIntoClientArea, or the swapchain alpha mode hiding it)
  evidence: probe with the root fill cleared shows a blurred see-through Acrylic (std 8.1, mean tracks the desktop behind) and a Mica/Tabbed color that differs from Opaque; same gpui-kit 0.10.0 / gpui-pre-windows 0.3.12 as the Portal
  timestamp: 2026-11-24T23:08:01.631Z

- hypothesis: environment - DirectComposition disabled (GPUI_DISABLE_DIRECT_COMPOSITION) so the swapchain uses DXGI_ALPHA_MODE_IGNORE
  evidence: Portal.2026-11-24.log never logs "Direct Composition is disabled."; the probe on the same machine composes with alpha
  timestamp: 2026-11-24T23:08:01.631Z

- hypothesis: config/data - the stored Backdrop never reaches the window
  evidence: the log shows "backdrop applied" with the right appearance for every value the maintainer chose (Tabbed, Mica, None, Acrylic), and apply_backdrop calls window.set_background_appearance directly
  timestamp: 2026-11-24T23:08:01.631Z

## Evidence

- timestamp: 2026-11-24T22:59:51.265Z
  checked: .planning/debug/knowledge-base.md (Phase 0)
  found: No knowledge base file exists; no MemPalace recall available in this session.
  implication: No known-pattern candidate; investigate from scratch.

- timestamp: 2026-11-24T23:02:39.332Z
  checked: apps/sucrose-portal/src/app.rs apply_backdrop (l.258-262), render (l.435-462), main.rs WindowOptions (l.147-157)
  found: apply_backdrop calls window.set_background_appearance(theme::appearance(..)) and logs "backdrop applied"; render paints div().relative().size_full() > background layer + v_flex().size_full().bg(cx.theme().background.opacity(0.78 with a backdrop, 1.0 without)). The Portal view is opened through gpui_kit::open_window (main.rs l.159).
  implication: the log line proves only that set_background_appearance was called, not that anything is visible. The Portal's own page tint is translucent (0.78) when a backdrop is active.

- timestamp: 2026-11-24T23:02:39.332Z
  checked: gpui-pre-windows-0.3.12 src/window.rs set_background_appearance (l.917-942), dwm_set_window_composition_attribute (l.1606-1628), set_window_composition_attribute (l.1630-1675); directx_renderer.rs render (l.349-357), create_swap_chain_for_composition (l.1298-1322)
  found: Blurred -> SetWindowCompositionAttribute ACCENT_ENABLE_ACRYLICBLURBEHIND (state 4, color 0,0,0,1); Mica -> DwmSetWindowAttribute(DWMWA_SYSTEMBACKDROP_TYPE, 2); MicaAlt -> (.., 4); Opaque -> accent state 0. Window is created with WS_EX_NOREDIRECTIONBITMAP, the swapchain is a DirectComposition swapchain with DXGI_ALPHA_MODE_PREMULTIPLIED, and every non-Opaque frame is cleared to [0,0,0,0] (Opaque clears to [1,1,1,1]). No DwmExtendFrameIntoClientArea anywhere.
  implication: GPUI does forward each value to DWM and leaves the swapchain transparent where nothing is painted, so whatever the app paints at alpha 1 hides the backdrop completely.

- timestamp: 2026-11-24T23:02:39.332Z
  checked: gpui-kit-0.10.0 src/lib.rs open_window (l.181-196); gpui-base-0.10.0 src/root.rs Root::render (l.246-277); gpui-component-0.10.0 src/root.rs WindowState RootPlugin::style (l.729-748)
  found: open_window wraps the Portal view in base::Root. Root::render builds div#root.relative().size_full() containing the app view, then runs each plugin's style(); gpui-component's WindowState plugin refines that surface with .bg(cx.theme().tokens.background) (plus font, text color and corner radii). Root's own style (Styled for Root, refine_style(&self.style)) is applied after the plugins and could override it, but the Portal never sets it.
  implication: a full-window fill of tokens.background is painted UNDER the Portal view, between the transparent swapchain clear and the Portal's 0.78 page tint.

- timestamp: 2026-11-24T23:02:39.332Z
  checked: gpui-component theme/mod.rs apply_semantic_tokens (l.630-650); apps/sucrose-portal/themes/sucrose.json
  found: tokens.background = colors.background; Sucrose Dark "background": "#202020" and Sucrose Light "#F3F3F3", both without an alpha (opaque). title_bar.background is "#00000000" (transparent), so the title bar adds nothing.
  implication: the root fill is opaque #202020 in Dark. Acrylic frame = clear(0) -> root #202020 a=1 -> tint #202020 a=0.78 = #202020; None frame = clear(1) -> root #202020 -> tint #202020 a=1 = #202020. Every backdrop value produces the same pixels, which matches "nothing changed at all".

- timestamp: 2026-11-24T23:02:39.332Z
  checked: docs/GPUI.md l.21; exp/GPUI/Sucrose.Portal/src/app.rs apply_theme (l.33-51)
  found: docs/GPUI.md already states "theme backgrounds need alpha for the backdrop to show". The prototype made theme.background translucent (theme.background.opacity(tint)) and title/status/sidebar too; the product Portal instead keeps the theme opaque and only lowers the alpha of its own page div (theme::page_alpha).
  implication: the product port moved the alpha from the theme background to an inner div, which the gpui-component root fill underneath defeats.

- timestamp: 2026-11-24T23:02:39.332Z
  checked: Portal.2026-11-24.log (all starts)
  found: "Using GPU: Intel(R) UHD Graphics", "Created device with Direct3D 11.1 feature level", never "Direct Composition is disabled." (the GPUI_DISABLE_DIRECT_COMPOSITION path); "backdrop applied ... supported=true" each start.
  implication: DirectComposition (premultiplied alpha) is in use on the maintainer's machine; the environment candidate "swapchain without alpha" is ruled out for this run.

- timestamp: 2026-11-24T23:08:01.631Z
  checked: Controlled probe (throwaway, outside the repo: C:\Users\Taiizor\AppData\Local\Temp\sucrose-backdrop-probe, src/main.rs + capture.ps1; target/ deleted afterwards). gpui-kit =0.10.0 resolved from the workspace Cargo.lock, toolchain 1.99.0, gpui_kit::open_window + TitleBar::window_options() exactly like the Portal, Dark theme, a size_full div with cx.theme().background.opacity(tint). Variant "root" = library default; variant "clear" = Root::update(..) sets root.style().background = transparent (Root style is refined after the plugin style). Window kept HWND_TOPMOST without activation, real screen grab (Graphics.CopyFromScreen of DWMWA_EXTENDED_FRAME_BOUNDS), 2698 samples on an 8 px grid below the title row. Probe closed after each run; tasklist shows no backdrop-probe.exe left.
  found: |
    root fill (Portal path), tint 0.78: opaque, blurred, mica, tabbed all = mean (10,10,10), std 0, 1 distinct color (identical pixels for every backdrop value; tokens.background = l 0.039 a 1.0 in the default dark theme)
    root cleared, tint 0.78: blurred = mean (20.4,20.5,21.6), std 1.7, 36 colors (= 0.78*10 + 0.22*blurred desktop of mean ~62); mica = 15.0 flat; tabbed = 15.0 flat; opaque = 64.0 flat (0.78*10 + 0.22*255, the white Opaque clear)
    root cleared, tint 0.0, blurred = mean (56,57,62), std 8.1, 261 colors vs the desktop behind it mean (61,62,67) std 40 -> a blurred copy of what is behind (visually confirmed: blurred-clear-0.0.png shows the blurred desktop, blurred-root-0.78.png is flat black)
  implication: H1 CONFIRMED by direct observation: with the gpui-component root fill every backdrop value gives the same flat pixels (the UAT symptom); removing only that fill makes Acrylic visibly blurred and see-through and makes Mica/Tabbed/None differ from each other. H2 REFUTED: gpui-pre-windows' Acrylic (SetWindowCompositionAttribute) and Mica/MicaAlt (DWMWA_SYSTEMBACKDROP_TYPE) both reach DWM and draw behind the client area of the NOREDIRECTIONBITMAP/DirectComposition window on build 26300 with Intel UHD; no DwmExtendFrameIntoClientArea is needed. (Mica/Tabbed showed a flat ~#212121 in the probe because the probe window was never activated, which matches DWM's inactive Mica fallback; not part of this bug.)

## Resolution

root_cause: gpui_kit::open_window wraps the Portal view in gpui_base::Root, and gpui-component's WindowState root plugin (gpui-component-0.10.0/src/root.rs, RootPlugin::style, l.729-742) refines that full-window #root surface with .bg(cx.theme().tokens.background). tokens.background is the Sucrose theme background (#202020 Dark / #F3F3F3 Light, alpha 1 in apps/sucrose-portal/themes/sucrose.json), so an opaque fill sits between the transparent swapchain clear (GPUI clears to [0,0,0,0] for non-Opaque appearances) and the Portal's content. The Portal's backdrop design (plan 03-17) only makes its own page div translucent (apps/sucrose-portal/src/app.rs render l.439-447, theme::page_alpha 0.78) and never clears the Root fill, so the blurred Acrylic or the Mica/Tabbed material DWM draws behind the client area is completely hidden and every Backdrop value renders the same color. The backdrop request itself works (log "backdrop applied", GPUI forwards it to SetWindowCompositionAttribute / DWMWA_SYSTEMBACKDROP_TYPE, probe shows it on this machine once the fill is gone).
fix:
verification:
files_changed: []
