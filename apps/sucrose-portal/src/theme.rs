//! The Portal's theme: the Sucrose `ThemeConfig` (light and dark), the stored theme mode (Light, Dark or System, D-21)
//! and the window backdrop (D-22).
//!
//! The colors come from the embedded `themes/sucrose.json`; they are never edited through `Theme::global_mut`, because a
//! direct edit does not reach the components that read semantic tokens (docs/GPUI.md). There is no theme folder and
//! no watcher (D-008): the file is parsed once at start.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, TITLE_BAR_HEIGHT, Theme, ThemeMode as ThemeShade, ThemeRegistry, TitleBar,
    h_flex, tooltip::Tooltip,
};
use gpui_kit::*;
use sucrose_core::{
    language::{Direction, Language},
    settings::{Backdrop, ThemeMode},
};

/// The Sucrose light and dark themes, embedded in the executable.
const SUCROSE_THEMES: &str = include_str!("../themes/sucrose.json");
/// The names of the two themes in [`SUCROSE_THEMES`].
const LIGHT_NAME: &str = "Sucrose Light";
const DARK_NAME: &str = "Sucrose Dark";

/// Registers the Sucrose themes as the light and dark theme of the application. Call once after `gpui_kit::init`; a theme
/// file that cannot be read keeps the library's default colors and is logged.
pub fn install(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    if let Err(error) = registry.load_themes_from_str(SUCROSE_THEMES) {
        tracing::error!(%error, "the Sucrose themes cannot be read, the default colors stay");
        return;
    }
    let light = registry.themes().get(&SharedString::from(LIGHT_NAME)).cloned();
    let dark = registry.themes().get(&SharedString::from(DARK_NAME)).cloned();
    let (Some(light), Some(dark)) = (light, dark) else {
        tracing::error!("the Sucrose theme file lacks its light or dark theme, the default colors stay");
        return;
    };
    // Only the registered configs are swapped here; the colors reach the components through `Theme::change` in
    // `apply_mode`, which reloads both semantic and component tokens.
    let theme = Theme::global_mut(cx);
    theme.light_theme = light;
    theme.dark_theme = dark;
}

/// Whether the window shows the dark theme under `mode` when the OS reports `appearance`.
pub fn effective_dark_for(mode: ThemeMode, appearance: WindowAppearance) -> bool {
    match mode {
        ThemeMode::Light => false,
        ThemeMode::Dark => true,
        ThemeMode::System => matches!(appearance, WindowAppearance::Dark | WindowAppearance::VibrantDark),
    }
}

/// Whether the window shows the dark theme under `mode` (System follows the window appearance).
pub fn effective_dark(mode: ThemeMode, window: &Window) -> bool {
    effective_dark_for(mode, window.appearance())
}

/// Switches the application theme to `mode`; Light and Dark are explicit, System follows `appearance`.
fn change(mode: ThemeMode, appearance: WindowAppearance, cx: &mut App) {
    let shade = if effective_dark_for(mode, appearance) {
        ThemeShade::Dark
    } else {
        ThemeShade::Light
    };
    Theme::change(shade, None, cx);
    tracing::info!(?mode, dark = shade.is_dark(), "theme applied");
}

/// Applies the stored theme mode before a window exists (the OS appearance stands in for the window's).
pub fn apply_initial(mode: ThemeMode, cx: &mut App) {
    let appearance = cx.window_appearance();
    change(mode, appearance, cx);
}

/// Applies the stored theme mode to the running window. In System mode the window's own appearance decides, so a live
/// OS change only needs this call again.
pub fn apply_mode(mode: ThemeMode, window: &mut Window, cx: &mut App) {
    change(mode, window.appearance(), cx);
}

/// The window background GPUI is told to use for the stored `backdrop`. `supported` is the platform capability: an OS that
/// cannot show a backdrop gets an opaque window and the stored value stays as it is (D-22).
pub fn appearance(backdrop: Backdrop, supported: bool) -> WindowBackgroundAppearance {
    if !supported {
        return WindowBackgroundAppearance::Opaque;
    }
    match backdrop {
        Backdrop::None => WindowBackgroundAppearance::Opaque,
        Backdrop::Mica => WindowBackgroundAppearance::MicaBackdrop,
        Backdrop::Acrylic => WindowBackgroundAppearance::Blurred,
        Backdrop::Tabbed => WindowBackgroundAppearance::MicaAltBackdrop,
    }
}

/// The appearances to set, in order, to move the window from `previous` to `target`. gpui-pre-windows 0.3.12 applies Opaque,
/// Transparent and Blurred through the accent policy and Mica/Mica Alt only through the DWM backdrop type, and clears
/// neither when it sets the other, so every change goes through Opaque first (WR-14). The same appearance again changes
/// nothing, so a repeated apply does not flash the window; `None` (not known yet) counts as changed.
pub fn appearance_steps(
    previous: Option<WindowBackgroundAppearance>,
    target: WindowBackgroundAppearance,
) -> Vec<WindowBackgroundAppearance> {
    if previous == Some(target) {
        return Vec::new();
    }
    if target == WindowBackgroundAppearance::Opaque {
        return vec![WindowBackgroundAppearance::Opaque];
    }
    vec![WindowBackgroundAppearance::Opaque, target]
}

/// The colors of the Warning alert and of the fallback toast's icon (UI-SPEC Color: Warning). The text on the alert
/// stays the theme's foreground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WarningColors {
    /// The alert's fill.
    pub background: Hsla,
    /// The alert's border.
    pub border: Hsla,
    /// The warning icon.
    pub icon: Hsla,
}

/// The warning icon on the dark theme (UI-SPEC Color: Warning).
const WARNING_ICON_DARK: u32 = 0x00FA_CC15;
/// The warning icon on the light theme (UI-SPEC Color: Warning).
const WARNING_ICON_LIGHT: u32 = 0x008A_6500;

/// The warning fill and border on the dark theme (UI-SPEC Color: Warning).
const WARNING_BOX_DARK: (u32, u32) = (0x003A_310E, 0x007B_6508);
/// The warning fill and border on the light theme (UI-SPEC Color: Warning).
const WARNING_BOX_LIGHT: (u32, u32) = (0x00FB_F3D6, 0x00C9_9401);

/// The warning colors of the theme on screen. Every use reads them here. They are fixed values, the `warning.background`
/// and `warning.border` of the theme file's editor-style group: gpui-component built without its `tree-sitter` feature,
/// as here, answers every color of that group with a transparent one.
pub fn warning_colors(cx: &App) -> WarningColors {
    let ((background, border), icon) = if cx.theme().is_dark() {
        (WARNING_BOX_DARK, WARNING_ICON_DARK)
    } else {
        (WARNING_BOX_LIGHT, WARNING_ICON_LIGHT)
    };
    WarningColors {
        background: rgb(background).into(),
        border: rgb(border).into(),
        icon: rgb(icon).into(),
    }
}

/// The alpha of the page tint while a backdrop or a background image is active (UI-SPEC Color: dominant).
const TINT_ALPHA: f32 = 0.78;

/// Whether the stored `backdrop` is actually on screen: the OS can show it and it is not None.
pub fn backdrop_active(backdrop: Backdrop, supported: bool) -> bool {
    supported && backdrop != Backdrop::None
}

/// The alpha of the tinted page background: a backdrop or a background image must show through it.
pub fn page_alpha(backdrop_active: bool, image_active: bool) -> f32 {
    if backdrop_active || image_active {
        TINT_ALPHA
    } else {
        1.0
    }
}

/// The fill of the base Root surface under the Portal view: transparent while a backdrop is active, so the DWM
/// backdrop shows through the page tint; None otherwise, which leaves gpui-component's opaque `tokens.background` fill
/// in place (an Opaque window clears to white, which would show under a translucent page or a background image).
pub fn root_fill(backdrop_active: bool) -> Option<Hsla> {
    backdrop_active.then(|| hsla(0., 0., 0., 0.))
}

/// Applies [`root_fill`] to the base Root that `gpui_kit::open_window` mounts under the Portal view. Returns false when
/// the window has no base Root yet (it is created after the view's constructor returns); the caller applies it again
/// later. The theme tokens are never touched: only the Root's own style changes.
pub fn apply_root_fill(backdrop_active: bool, window: &mut Window, cx: &mut App) -> bool {
    // `Root::update` panics in a window without a base Root, so the entity is looked up here instead.
    let Some(root) = window.root::<gpui_kit::base::Root>().flatten() else {
        return false;
    };
    root.update(cx, |root, cx| {
        // Root's own style is refined after the plugin styles, so this wins over the plugin's opaque fill; None
        // leaves the plugin fill.
        root.style().background = root_fill(backdrop_active).map(Into::into);
        cx.notify();
    });
    true
}

/// Calls `on_change` when the OS switches between light and dark, but only while `is_system` says the stored mode is
/// System: an explicit Light or Dark ignores the OS. The window reports the change as an event, so nothing polls.
pub fn follow_os<T: 'static>(
    window: &mut Window,
    cx: &mut Context<T>,
    is_system: impl Fn(&T) -> bool + 'static,
    mut on_change: impl FnMut(&mut T, &mut Window, &mut Context<T>) + 'static,
) -> Subscription {
    cx.observe_window_appearance(window, move |this, window, cx| {
        if is_system(this) {
            on_change(this, window, cx);
        }
    })
}

/// The layout direction of the language the Portal shows: the one source every mirrored layout reads. It follows the locale
/// that [`crate::i18n::apply_language`] set, so a live switch changes it with the texts; no screen compares language codes.
pub fn direction() -> Direction {
    Language::from_code(&crate::i18n::applied_locale()).map_or(Direction::Ltr, |language| language.direction())
}

/// A horizontal row whose first child sits on the start edge: left to right in LTR, reversed in RTL (D-23). It is the
/// only place a row is reversed. `justify_start` and `justify_end` stay physical edges in a reversed row, so a row that packs its
/// children uses `justify_flex_start` and `justify_flex_end` (gpui-base), which follow the row.
pub fn row() -> Div {
    let row = h_flex();
    if direction().is_rtl() {
        row.flex_row_reverse()
    } else {
        row
    }
}

/// The room between the window title and the start edge of the title bar: what gpui-component's `TitleBar` pads its
/// start edge with on Windows and Linux.
const TITLE_INSET: Pixels = px(12.);

/// gpui-component's `TitleBar` for a window whose title is a [`title_text`]. On Windows and Linux the component pads the
/// start edge of the bar by [`TITLE_INSET`] itself. On macOS it pads the left in every direction (80 px, the room of the
/// window buttons the OS draws there), so the title of a right-to-left window would end at the very edge of the window.
/// In RTL the bar therefore sets the inset at its start edge itself: the value the component already has there on
/// Windows and Linux, the room that is missing on macOS. In LTR it sets nothing, because a left padding of ours would
/// replace the 80 px of macOS. The macOS side is read in the pinned source, not run (docs/GPUI.md "Right-to-left
/// (D-23)", limit 5).
pub fn title_bar() -> TitleBar {
    let bar = TitleBar::new();
    if direction().is_rtl() {
        bar.pad_start(TITLE_INSET)
    } else {
        bar
    }
}

/// The title of a window as the child of a [`title_bar`]: at the start edge of the bar, the left in LTR and the right
/// in RTL, where the legacy title bar had it when the whole window mirrored. The bar that takes the children is a
/// physical row of the component (only its caption buttons follow the layout direction), so the title sits in a row of
/// ours that fills that bar.
pub fn title_text(title: impl IntoElement) -> Div {
    row().flex_1().child(
        div()
            .debug_selector(|| "window-title".to_string())
            .text_xs()
            .child(title),
    )
}

/// Which window button [`title_button`] draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleButton {
    /// Minimize the window.
    Minimize,
    /// Close the window.
    Close,
}

/// A window button drawn by the app inside a [`title_bar`] whose own window controls are off (`window_controls(false)`):
/// as wide as the bar is high ([`TITLE_BAR_HEIGHT`], gpui-component's own constant), the small window icon, the theme's secondary
/// colors on hover and press (the danger colors for Close), as gpui-component's own controls. `selector` is the debug selector
/// the tests find it by; `on_click` is what the click does.
///
/// The left mouse down is stopped (`prevent_default` and `stop_propagation`, as gpui-component's Linux controls do) and the
/// action runs on the click. On Windows the bar's Drag area is inserted before the areas of its children and the hit test
/// answers the first area under the pointer, so over a child of the bar it answers `HTCAPTION`; gpui-pre-windows forwards that
/// non-client mouse down to GPUI and starts the window move only when no listener stopped it. A gpui-component `Button`
/// only prevents the default, so inside the bar it can start a window move instead of a click (docs/GPUI.md).
pub fn title_button(
    kind: TitleButton,
    selector: &'static str,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    TitleButtonView {
        kind,
        selector,
        on_click: std::rc::Rc::new(on_click),
    }
}

/// The element behind [`title_button`]; it reads the theme when it is drawn.
#[derive(IntoElement)]
struct TitleButtonView {
    kind: TitleButton,
    selector: &'static str,
    on_click: ClickAction,
}

/// What a [`title_button`] does on a click.
type ClickAction = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;

impl RenderOnce for TitleButtonView {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme();
        let (icon, hover_bg, active_bg, hover_fg) = match self.kind {
            TitleButton::Minimize => (
                IconName::WindowMinimize,
                colors.secondary_hover,
                colors.secondary_active,
                colors.secondary_foreground,
            ),
            TitleButton::Close => (
                IconName::WindowClose,
                colors.danger,
                colors.danger_active,
                colors.danger_foreground,
            ),
        };
        let selector = self.selector;
        let on_click = self.on_click;
        div()
            .id(selector)
            .debug_selector(move || selector.to_string())
            .flex()
            .w(TITLE_BAR_HEIGHT)
            .h_full()
            .flex_shrink_0()
            .justify_center()
            .items_center()
            .text_color(colors.foreground)
            .hover(move |style| style.bg(hover_bg).text_color(hover_fg))
            .active(move |style| style.bg(active_bg).text_color(hover_fg))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                on_click(window, cx);
            })
            .child(Icon::new(icon).small())
    }
}

/// Styling helpers by logical edge: `start` is the left edge in LTR and the right edge in RTL, `end` the opposite. They read
/// [`direction`], so a call site needs no `cx` and no language check. Physical edge calls are kept out of the Portal's own
/// views by the test `no_physical_edges_outside_the_allow_list`.
// Some helpers (padding, margins, borders and rounded corners by logical edge) have no caller outside the tests yet, as the
// Portal's own views needed none after the conversion of plan 05-04; the expectation goes unfulfilled, and so fails the
// build, once they all have one, which is the signal to remove this line.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "kept for the surfaces of later plans; each has a test")
)]
pub trait Mirror: Styled + Sized {
    /// Padding on the start edge.
    fn pad_start(self, length: impl Into<DefiniteLength> + Clone) -> Self {
        if direction().is_rtl() {
            self.pr(length)
        } else {
            self.pl(length)
        }
    }

    /// Padding on the end edge.
    fn pad_end(self, length: impl Into<DefiniteLength> + Clone) -> Self {
        if direction().is_rtl() {
            self.pl(length)
        } else {
            self.pr(length)
        }
    }

    /// Margin on the start edge.
    fn margin_start(self, length: impl Into<Length> + Clone) -> Self {
        if direction().is_rtl() {
            self.mr(length)
        } else {
            self.ml(length)
        }
    }

    /// Margin on the end edge.
    fn margin_end(self, length: impl Into<Length> + Clone) -> Self {
        if direction().is_rtl() {
            self.ml(length)
        } else {
            self.mr(length)
        }
    }

    /// The distance from the start edge of the positioned ancestor.
    fn inset_start(self, length: impl Into<Length> + Clone) -> Self {
        if direction().is_rtl() {
            self.right(length)
        } else {
            self.left(length)
        }
    }

    /// The distance from the end edge of the positioned ancestor.
    fn inset_end(self, length: impl Into<Length> + Clone) -> Self {
        if direction().is_rtl() {
            self.left(length)
        } else {
            self.right(length)
        }
    }

    /// Border width on the start edge.
    fn border_start(mut self, width: impl Into<AbsoluteLength>) -> Self {
        let width = Some(width.into());
        let widths = &mut self.style().border_widths;
        if direction().is_rtl() {
            widths.right = width;
        } else {
            widths.left = width;
        }
        self
    }

    /// Border width on the end edge.
    fn border_end(mut self, width: impl Into<AbsoluteLength>) -> Self {
        let width = Some(width.into());
        let widths = &mut self.style().border_widths;
        if direction().is_rtl() {
            widths.left = width;
        } else {
            widths.right = width;
        }
        self
    }

    /// Corner radius of both start corners.
    fn round_start(self, radius: impl Into<AbsoluteLength> + Clone) -> Self {
        if direction().is_rtl() {
            self.rounded_r(radius)
        } else {
            self.rounded_l(radius)
        }
    }

    /// Corner radius of both end corners.
    fn round_end(self, radius: impl Into<AbsoluteLength> + Clone) -> Self {
        if direction().is_rtl() {
            self.rounded_l(radius)
        } else {
            self.rounded_r(radius)
        }
    }

    /// The children follow each other from the start edge: a flex row, reversed in RTL. For an element that is already
    /// `flex()` and so cannot be built with [`row`].
    fn row_dir(self) -> Self {
        if direction().is_rtl() {
            self.flex_row_reverse()
        } else {
            self.flex_row()
        }
    }

    /// Aligns the text to the start edge: left in LTR, right in RTL. A text container uses this, so an English fallback
    /// run inside a mirrored layout sits at the start edge too. The alignment is inherited by the children.
    fn text_start(self) -> Self {
        if direction().is_rtl() {
            self.text_right()
        } else {
            self.text_left()
        }
    }

    /// Aligns the text to the end edge: right in LTR, left in RTL.
    fn text_end(self) -> Self {
        if direction().is_rtl() {
            self.text_left()
        } else {
            self.text_right()
        }
    }
}

impl<T: Styled> Mirror for T {}

/// Whether the icon `name` points sideways, so it flips in `direction` (UI-SPEC Mirroring): the arrows and chevrons, the
/// magnifier (its handle) and the counter-clockwise arrow.
pub fn icon_flips(name: &IconName, direction: Direction) -> bool {
    direction.is_rtl()
        && matches!(
            name,
            IconName::ArrowLeft
                | IconName::ArrowRight
                | IconName::ChevronLeft
                | IconName::ChevronRight
                | IconName::Search
                | IconName::RotateCcw
        )
}

/// The icon `name`, mirrored horizontally in RTL when it has a direction. Every call site that shows one of the six
/// directional icons builds it through this, so no screen decides on its own (the test
/// `no_directional_icon_outside_flip_icon` fails on a call site that does not).
pub fn flip_icon(name: IconName) -> Icon {
    let flip = icon_flips(&name, direction());
    let icon = Icon::new(name);
    if flip {
        icon.transform(Transformation::scale(size(-1., 1.)))
    } else {
        icon
    }
}

/// What a text run is set as inside a sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Run {
    /// A right-to-left run (a sentence of an RTL language).
    Rtl,
    /// A left-to-right run (an English fallback, a number, a path).
    Ltr,
    /// The direction of the first letter (a value of unknown direction, such as a theme title).
    FirstStrong,
}

/// The Unicode embeddings: right-to-left and left-to-right embedding, and the pop that closes either. Not the isolates
/// (U+2066 .. U+2069): DirectWrite, which lays out GPUI's text on Windows, ignores them (`docs/GPUI.md` limit 2).
const RLE: char = '\u{202B}';
const LRE: char = '\u{202A}';
const PDF: char = '\u{202C}';

/// Whether `character` is a bidirectional control: a mark, an embedding, an override or an isolate.
fn is_bidi_control(character: char) -> bool {
    matches!(character, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// `text` without the bidirectional controls it carries. A value that comes from a theme file or the file system is
/// cleaned with this before it is wrapped, so it cannot close its run early or reorder the sentence around it (T-05-04).
pub fn strip_bidi_controls(text: &str) -> String {
    text.chars().filter(|character| !is_bidi_control(*character)).collect()
}

/// Whether `character` is a letter of a right-to-left script (Unicode bidirectional class R or AL): Hebrew, Arabic,
/// Syriac, Thaana, N'Ko and the other scripts of U+0590 .. U+08FF (the range the legacy `IsRightToLeftText` looked
/// at), their presentation forms and the right-to-left blocks of the supplementary planes.
fn is_rtl_letter(character: char) -> bool {
    character.is_alphabetic()
        && matches!(
            character,
            '\u{0590}'..='\u{08FF}'
                | '\u{FB1D}'..='\u{FDFF}'
                | '\u{FE70}'..='\u{FEFE}'
                | '\u{10800}'..='\u{10FFF}'
                | '\u{1E800}'..='\u{1EFFF}'
        )
}

/// Whether the first letter of `text` is a right-to-left one: the direction a first-strong isolate gives a text (UAX #9
/// rules P2 and P3), decided by letters. A text without a letter (digits and punctuation only) is left to right, as a
/// first-strong isolate without a strong character is.
fn first_letter_is_rtl(text: &str) -> bool {
    text.chars()
        .find(|character| character.is_alphabetic())
        .is_some_and(is_rtl_letter)
}

/// `text` as one embedded run of the given kind (Unicode embeddings, U+202B or U+202A ... U+202C): its own order is
/// kept, a period or a value at its end stays on its side, and a word of the other direction inside it does not split
/// it. A first-strong run is embedded in the direction of its first letter.
pub fn bidi_wrap(text: &str, run: Run) -> String {
    let rtl = match run {
        Run::Rtl => true,
        Run::Ltr => false,
        Run::FirstStrong => first_letter_is_rtl(text),
    };
    let mut wrapped = String::with_capacity(text.len() + 6);
    wrapped.push(if rtl { RLE } else { LRE });
    wrapped.push_str(text);
    wrapped.push(PDF);
    wrapped
}

/// `text` as it is drawn in its own direction (UI-SPEC Mixed-direction text): cleaned of bidirectional controls and
/// embedded in the direction of its first letter, in every language of the Portal. For a text that comes from a theme
/// file (a title, a description) at the place it is drawn: a Hebrew or Arabic title is ordered from the right in an
/// English Portal too, and no title reorders what stands next to it. The legacy card set the flow direction of both texts
/// from the text. Accessible names, search and the clipboard keep the plain text; a tooltip is drawn, so a theme text's
/// tooltip gets this form through [`own_direction_tip`].
pub fn own_direction(text: &str) -> SharedString {
    SharedString::from(bidi_wrap(&strip_bidi_controls(text), Run::FirstStrong))
}

/// The widest a text tooltip is, in pixels. The legacy Portal's tooltips were WPF-UI 4.3.0's implicit `ToolTip` style:
/// `MaxWidth` 260 on its border and `TextWrapping` `WrapWithOverflow` (the package is pinned by
/// `Directory.Packages.props:4`, the style merged by `src/Portal/Sucrose.Portal/App.xaml:12`). A longer text wraps.
/// GPUI lays a native tooltip out at its smallest size, and a text wraps only at a known width, so a tooltip without a
/// width is one line as wide as its text (docs/GPUI.md).
pub const TOOLTIP_MAX_WIDTH: f32 = 260.0;

/// A text tooltip of at most [`TOOLTIP_MAX_WIDTH`], its text aligned right or left. Every text tooltip of the Portal is
/// built here. A word longer than the line is broken by GPUI's wrap so the whole text stays visible, where the legacy
/// `WrapWithOverflow` let it run past the box (maintainer 2026-12-08). The legacy style's 12 px font, 16 px line
/// height and justified alignment are not taken over: the tooltip keeps gpui-component's text size (Sucrose's own
/// design language). In a test build the text and the alignment are recorded (log keys `tooltip`, `tooltip-align`).
fn tip_with(text: SharedString, right: bool) -> Tooltip {
    #[cfg(test)]
    {
        crate::i18n::test_log::note("tooltip", &text);
        crate::i18n::test_log::note("tooltip-align", if right { "right" } else { "left" });
    }
    let tip = Tooltip::new(text).max_w(px(TOOLTIP_MAX_WIDTH));
    if right { tip.text_right() } else { tip.text_left() }
}

/// The tooltip of a text the Portal composed in the UI's language (`tr`, `tr_with`, `tr_count_with`, `composed_line`,
/// `isolated_value`, a drawn category name), aligned to the UI's start edge: right in Arabic and Hebrew, left elsewhere.
/// The direction is read when the tooltip is built, so a live language switch is followed. GPUI draws a tooltip through
/// the same left-to-right DirectWrite paragraph as any line (docs/GPUI.md limit 2), so the text must already be in its
/// drawn form. A text of a theme file goes through [`own_direction_tip`] instead.
pub fn text_tip(text: impl Into<SharedString>) -> Tooltip {
    tip_with(text.into(), direction().is_rtl())
}

/// The tooltip of a text that is not the Portal's own sentence (a theme file's title, description or help): drawn
/// through [`own_direction`] (its bidirectional controls removed, embedded in the direction of its first letter) and
/// aligned by that same first letter, in every UI language. This follows the legacy card, which set the flow direction of
/// each text from the text itself (`LibraryCard.xaml.cs:100-101`, `StoreCard.xaml.cs:505-506`; maintainer 2026-12-08):
/// an Arabic description in a Turkish Portal is right-aligned and embedded right to left, an English text in an Arabic
/// Portal is left-aligned.
pub fn own_direction_tip(text: &str) -> Tooltip {
    tip_with(own_direction(text), first_letter_is_rtl(text))
}

/// The builder that `.tooltip(...)` takes for [`text_tip`]: the text is fixed once, the tooltip is built on each hover.
pub fn text_tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |window, cx| text_tip(text.clone()).build(window, cx)
}

/// The builder that `.tooltip(...)` takes for [`own_direction_tip`]: the plain text is kept, the tooltip is built from it
/// on each hover.
pub fn own_direction_tooltip(text: &str) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.to_owned();
    move |window, cx| own_direction_tip(&text).build(window, cx)
}

#[cfg(test)]
pub(crate) mod tests {
    use gpui_kit::WindowAppearance;
    use sucrose_core::settings::ThemeMode;

    use gpui_kit::WindowBackgroundAppearance;
    use sucrose_core::settings::Backdrop;

    use gpui_kit::base::Root;
    use gpui_kit::{
        AppContext as _, Context, Fill, IntoElement, Render, Styled as _, TestAppContext, VisualTestContext, Window,
        div,
    };

    use super::{
        DARK_NAME, LIGHT_NAME, Mirror as _, Run, SUCROSE_THEMES, WARNING_ICON_DARK, WARNING_ICON_LIGHT, appearance,
        appearance_steps, apply_root_fill, backdrop_active, bidi_wrap, direction, effective_dark_for, icon_flips,
        own_direction, page_alpha, root_fill, row, strip_bidi_controls, title_bar,
    };
    use crate::i18n::test_log;
    use gpui_kit::assets::IconName;
    use gpui_kit::{FlexDirection, TextAlign, px};
    use sucrose_core::language::Direction;

    /// A view with nothing in it: the tests look at the Root around it.
    struct Blank;

    impl Render for Blank {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    /// Applies the fill the stored `backdrop` calls for and returns the background of the Root's own style.
    fn apply_for(
        backdrop: Backdrop,
        root: &gpui_kit::Entity<Root>,
        cx: &mut VisualTestContext,
    ) -> (bool, Option<Fill>) {
        let applied = cx.update(|window, cx| apply_root_fill(backdrop_active(backdrop, true), window, cx));
        let background = root.update(cx, |root, _| root.style().background.clone());
        (applied, background)
    }

    #[gpui_kit::test]
    fn theme_apply_root_fill_clears_and_restores_the_base_root(cx: &mut TestAppContext) {
        let (root, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|_| Blank);
            Root::new(view, window, cx)
        });
        let transparent: Option<Fill> = root_fill(true).map(Into::into);
        assert!(transparent.is_some());

        // None → Mica: cleared.
        assert_eq!(apply_for(Backdrop::Mica, &root, cx), (true, transparent.clone()));
        // Mica → Acrylic: stays cleared.
        assert_eq!(apply_for(Backdrop::Acrylic, &root, cx), (true, transparent.clone()));
        // Acrylic → None: the plugin's opaque fill shows again.
        assert_eq!(apply_for(Backdrop::None, &root, cx), (true, None));
        // None → Tabbed: cleared once more.
        assert_eq!(apply_for(Backdrop::Tabbed, &root, cx), (true, transparent));
    }

    #[gpui_kit::test]
    fn theme_apply_root_fill_reports_a_window_without_a_base_root(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        assert!(!cx.update(|window, cx| apply_root_fill(true, window, cx)));
        assert!(!cx.update(|window, cx| apply_root_fill(false, window, cx)));
    }

    #[test]
    fn theme_root_fill_is_transparent_only_while_a_backdrop_shows() {
        let fill = root_fill(true).expect("a transparent fill while a backdrop shows");
        assert!(fill.is_transparent());
        assert_eq!(root_fill(false), None);
    }

    #[test]
    fn theme_root_fill_follows_the_backdrop_mapping() {
        for backdrop in Backdrop::ALL {
            for supported in [true, false] {
                let expected = supported && matches!(backdrop, Backdrop::Mica | Backdrop::Acrylic | Backdrop::Tabbed);
                assert_eq!(
                    root_fill(backdrop_active(*backdrop, supported)).is_some(),
                    expected,
                    "{backdrop:?} supported={supported}"
                );
            }
        }
    }

    #[test]
    fn theme_backdrop_maps_to_the_window_background() {
        assert_eq!(appearance(Backdrop::None, true), WindowBackgroundAppearance::Opaque);
        assert_eq!(
            appearance(Backdrop::Mica, true),
            WindowBackgroundAppearance::MicaBackdrop
        );
        assert_eq!(appearance(Backdrop::Acrylic, true), WindowBackgroundAppearance::Blurred);
        assert_eq!(
            appearance(Backdrop::Tabbed, true),
            WindowBackgroundAppearance::MicaAltBackdrop
        );
    }

    #[test]
    fn theme_appearance_steps_resets_before_a_changed_target() {
        use WindowBackgroundAppearance::{Blurred, MicaAltBackdrop, MicaBackdrop, Opaque};

        assert_eq!(appearance_steps(Some(Blurred), MicaBackdrop), [Opaque, MicaBackdrop]);
        assert_eq!(
            appearance_steps(Some(Blurred), MicaAltBackdrop),
            [Opaque, MicaAltBackdrop]
        );
        assert_eq!(appearance_steps(Some(MicaBackdrop), Blurred), [Opaque, Blurred]);
        assert_eq!(appearance_steps(Some(Opaque), MicaBackdrop), [Opaque, MicaBackdrop]);
        assert_eq!(appearance_steps(Some(MicaAltBackdrop), Opaque), [Opaque]);
    }

    #[test]
    fn theme_appearance_steps_is_empty_when_nothing_changes() {
        use WindowBackgroundAppearance::{Blurred, Opaque};

        assert!(appearance_steps(Some(Blurred), Blurred).is_empty());
        assert!(appearance_steps(Some(Opaque), Opaque).is_empty());
    }

    #[test]
    fn theme_appearance_steps_treats_an_unknown_previous_as_changed() {
        use WindowBackgroundAppearance::{Blurred, Opaque};

        assert_eq!(appearance_steps(None, Blurred), [Opaque, Blurred]);
        assert_eq!(appearance_steps(None, Opaque), [Opaque]);
    }

    #[test]
    fn theme_backdrop_is_opaque_where_the_os_cannot_show_it() {
        for backdrop in Backdrop::ALL {
            assert_eq!(
                appearance(*backdrop, false),
                WindowBackgroundAppearance::Opaque,
                "{backdrop:?}"
            );
        }
    }

    #[test]
    fn theme_page_is_opaque_only_without_a_backdrop_and_an_image() {
        assert!((page_alpha(false, false) - 1.0).abs() < f32::EPSILON);
        assert!((page_alpha(true, false) - 0.78).abs() < f32::EPSILON);
        assert!((page_alpha(false, true) - 0.78).abs() < f32::EPSILON);
        assert!((page_alpha(true, true) - 0.78).abs() < f32::EPSILON);
    }

    #[test]
    fn theme_light_and_dark_ignore_the_os_appearance() {
        for appearance in [WindowAppearance::Light, WindowAppearance::Dark] {
            assert!(!effective_dark_for(ThemeMode::Light, appearance));
            assert!(effective_dark_for(ThemeMode::Dark, appearance));
        }
    }

    #[test]
    fn theme_system_follows_the_os_appearance() {
        assert!(effective_dark_for(ThemeMode::System, WindowAppearance::Dark));
        assert!(effective_dark_for(ThemeMode::System, WindowAppearance::VibrantDark));
        assert!(!effective_dark_for(ThemeMode::System, WindowAppearance::Light));
        assert!(!effective_dark_for(ThemeMode::System, WindowAppearance::VibrantLight));
    }

    #[test]
    fn theme_file_has_the_light_and_the_dark_theme() {
        let set: serde_json::Value = serde_json::from_str(SUCROSE_THEMES).expect("the embedded theme file is JSON");
        let themes = set["themes"].as_array().expect("a themes list");
        let find = |name: &str| themes.iter().find(|theme| theme["name"] == name);
        assert_eq!(find(LIGHT_NAME).expect("light theme")["mode"], "light");
        assert_eq!(find(DARK_NAME).expect("dark theme")["mode"], "dark");
        assert_eq!(find(DARK_NAME).expect("dark theme")["colors"]["background"], "#202020");
        assert_eq!(
            find(LIGHT_NAME).expect("light theme")["colors"]["background"],
            "#F3F3F3"
        );
    }

    /// The relative luminance of a `#RRGGBB` color (WCAG 2.x).
    fn luminance(hex: &str) -> f64 {
        let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).expect("a six digit hex color");
        let channel = |shift: u32| {
            let srgb = f64::from((value >> shift) & 0xFF) / 255.0;
            if srgb <= 0.039_28 {
                srgb / 12.92
            } else {
                ((srgb + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }

    /// The contrast ratio of two `#RRGGBB` colors.
    fn contrast(one: &str, other: &str) -> f64 {
        let (a, b) = (luminance(one), luminance(other));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// The text color, the warning fill and border of a theme of the embedded file.
    fn warning_hexes(name: &str) -> (String, String, String) {
        let set: serde_json::Value = serde_json::from_str(SUCROSE_THEMES).expect("the embedded theme file is JSON");
        let theme = set["themes"]
            .as_array()
            .and_then(|themes| themes.iter().find(|theme| theme["name"] == name))
            .expect("the theme exists");
        let text = |value: &serde_json::Value| value.as_str().expect("a hex color").to_owned();
        (
            text(&theme["colors"]["foreground"]),
            text(&theme["highlight"]["warning.background"]),
            text(&theme["highlight"]["warning.border"]),
        )
    }

    #[test]
    fn theme_warning_text_has_at_least_4_5_to_1_on_the_warning_fill_in_both_themes() {
        for (name, icon) in [(LIGHT_NAME, WARNING_ICON_LIGHT), (DARK_NAME, WARNING_ICON_DARK)] {
            let (foreground, background, _) = warning_hexes(name);
            assert!(
                contrast(&foreground, &background) >= 4.5,
                "{name}: text {foreground} on {background} is {:.2}:1",
                contrast(&foreground, &background)
            );
            let icon = format!("#{icon:06X}");
            assert!(
                contrast(&icon, &background) >= 3.0,
                "{name}: icon {icon} on {background} is {:.2}:1",
                contrast(&icon, &background)
            );
        }
    }

    #[test]
    fn theme_warning_fill_and_border_are_the_ui_spec_values() {
        assert_eq!(warning_hexes(LIGHT_NAME).1, "#FBF3D6");
        assert_eq!(warning_hexes(LIGHT_NAME).2, "#C99401");
        assert_eq!(warning_hexes(DARK_NAME).1, "#3A310E");
        assert_eq!(warning_hexes(DARK_NAME).2, "#7B6508");
        assert_eq!((WARNING_ICON_DARK, WARNING_ICON_LIGHT), (0x00FA_CC15, 0x008A_6500));
    }

    #[gpui_kit::test]
    fn a_warning_is_drawn_on_the_fill_and_border_of_the_theme_file(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(super::install);
        for (shade, name) in [
            (super::ThemeShade::Light, LIGHT_NAME),
            (super::ThemeShade::Dark, DARK_NAME),
        ] {
            cx.update(|cx| {
                super::Theme::change(shade, None, cx);
                let colors = super::warning_colors(cx);
                let (_, background, border) = warning_hexes(name);
                let color = |hex: &str| -> gpui_kit::Hsla {
                    gpui_kit::rgb(u32::from_str_radix(hex.trim_start_matches('#'), 16).expect("a hex color")).into()
                };
                assert_eq!(colors.background, color(&background), "{name}");
                assert_eq!(colors.border, color(&border), "{name}");
                assert!(
                    colors.background.a == 1.0 && colors.border.a == 1.0,
                    "{name}: {colors:?}"
                );
            });
        }
    }

    /// Makes the locale of this test's thread `locale`, as `apply_language` does in a test build.
    fn speak(locale: &str) {
        test_log::set_locale(locale);
    }

    #[test]
    fn theme_direction_follows_the_applied_locale() {
        for rtl in ["ar", "he"] {
            speak(rtl);
            assert_eq!(direction(), Direction::Rtl, "{rtl}");
        }
        for ltr in ["en", "tr", "de", "zh", "ja", "hi", "ru"] {
            speak(ltr);
            assert_eq!(direction(), Direction::Ltr, "{ltr}");
        }
        speak("xx");
        assert_eq!(direction(), Direction::Ltr, "a locale outside the 25 is left to right");
    }

    #[test]
    fn theme_row_is_reversed_in_rtl_and_only_there() {
        speak("en");
        assert_eq!(row().style().flex_direction, Some(FlexDirection::Row));
        speak("ar");
        assert_eq!(row().style().flex_direction, Some(FlexDirection::RowReverse));
        speak("he");
        assert_eq!(row().style().flex_direction, Some(FlexDirection::RowReverse));
    }

    /// The inset of the window title (finding N-1 of the 05-03 review). Read on the bar's own style, because the effect is
    /// on macOS and only the pinned source of the component says what it adds there: 80 px at the left in every direction.
    #[test]
    fn theme_title_bar_is_inset_at_its_start_edge_in_rtl_and_sets_nothing_in_ltr() {
        speak("en");
        let mut bar = title_bar();
        let padding = &bar.style().padding;
        assert_eq!(
            (padding.left, padding.right),
            (None, None),
            "left to right: the padding of the component stays, the 80 px of macOS too"
        );
        for rtl in ["ar", "he"] {
            speak(rtl);
            let mut bar = title_bar();
            let padding = &bar.style().padding;
            assert_eq!(
                padding.right,
                Some(px(12.).into()),
                "{rtl}: the start edge is the right"
            );
            assert_eq!(padding.left, None, "{rtl}: the left padding of the component stays");
        }
        speak("en");
    }

    #[test]
    fn theme_start_and_end_edges_swap_in_rtl() {
        speak("en");
        let mut ltr = div()
            .pad_start(px(1.))
            .pad_end(px(2.))
            .margin_start(px(3.))
            .margin_end(px(4.))
            .inset_start(px(5.))
            .inset_end(px(6.))
            .border_start(px(7.))
            .border_end(px(8.))
            .text_start();
        let style = ltr.style();
        assert_eq!(style.padding.left, Some(px(1.).into()));
        assert_eq!(style.padding.right, Some(px(2.).into()));
        assert_eq!(style.margin.left, Some(px(3.).into()));
        assert_eq!(style.margin.right, Some(px(4.).into()));
        assert_eq!(style.inset.left, Some(px(5.).into()));
        assert_eq!(style.inset.right, Some(px(6.).into()));
        assert_eq!(style.border_widths.left, Some(px(7.).into()));
        assert_eq!(style.border_widths.right, Some(px(8.).into()));
        assert_eq!(style.text.text_align, Some(TextAlign::Left));

        speak("ar");
        let mut rtl = div()
            .pad_start(px(1.))
            .pad_end(px(2.))
            .margin_start(px(3.))
            .margin_end(px(4.))
            .inset_start(px(5.))
            .inset_end(px(6.))
            .border_start(px(7.))
            .border_end(px(8.))
            .text_start();
        let style = rtl.style();
        assert_eq!(style.padding.right, Some(px(1.).into()));
        assert_eq!(style.padding.left, Some(px(2.).into()));
        assert_eq!(style.margin.right, Some(px(3.).into()));
        assert_eq!(style.margin.left, Some(px(4.).into()));
        assert_eq!(style.inset.right, Some(px(5.).into()));
        assert_eq!(style.inset.left, Some(px(6.).into()));
        assert_eq!(style.border_widths.right, Some(px(7.).into()));
        assert_eq!(style.border_widths.left, Some(px(8.).into()));
        assert_eq!(style.text.text_align, Some(TextAlign::Right));
        assert_eq!(div().text_end().style().text.text_align, Some(TextAlign::Left));
    }

    #[test]
    fn theme_start_corners_round_on_the_start_side() {
        speak("en");
        let mut ltr = div().round_start(px(4.));
        let corners = &ltr.style().corner_radii;
        assert!(corners.top_left.is_some() && corners.bottom_left.is_some());
        assert!(corners.top_right.is_none() && corners.bottom_right.is_none());
        speak("he");
        let mut rtl = div().round_start(px(4.));
        let corners = &rtl.style().corner_radii;
        assert!(corners.top_right.is_some() && corners.bottom_right.is_some());
        assert!(corners.top_left.is_none() && corners.bottom_left.is_none());
        let mut end = div().round_end(px(4.));
        let corners = &end.style().corner_radii;
        assert!(corners.top_left.is_some() && corners.top_right.is_none());
    }

    #[test]
    fn rtl_text_aligns_to_the_start_edge() {
        use gpui_kit::Styled as _;
        let align = |code: &str| {
            speak(code);
            let mut container = gpui_kit::div().text_start();
            container.style().text.text_align
        };
        assert_eq!(align("en"), Some(TextAlign::Left));
        assert_eq!(align("ar"), Some(TextAlign::Right));
        assert_eq!(align("he"), Some(TextAlign::Right));
        // An English fallback text is one left-to-right run inside the container that aligns right: the run is embedded,
        // the container decides the edge. The sentence rule is asked with the English text of a key as what the lookup
        // returned, so this needs no key that Arabic has no text for. Nothing is drawn here: the test reads the style of
        // the container and the code points of the text, and the alignment on screen rests on a capture.
        speak("ar");
        let key = "Portal.MainWindow.MenuLibrary";
        let english = rust_i18n::t!(key, locale = "en").into_owned();
        let fallback = crate::i18n::isolate_sentence(key, english.clone(), &english);
        assert!(
            fallback.starts_with(super::LRE) && fallback.ends_with(super::PDF),
            "{fallback:?}"
        );
        speak("en");
    }

    #[test]
    fn theme_only_the_six_directional_icons_flip_and_only_in_rtl() {
        for name in [
            IconName::ArrowLeft,
            IconName::ArrowRight,
            IconName::ChevronLeft,
            IconName::ChevronRight,
            IconName::Search,
            IconName::RotateCcw,
        ] {
            assert!(icon_flips(&name, Direction::Rtl));
            assert!(!icon_flips(&name, Direction::Ltr));
        }
        for name in [
            IconName::Monitor,
            IconName::Lock,
            IconName::Trash,
            IconName::Plus,
            IconName::Check,
            IconName::X,
            IconName::Play,
            IconName::Pause,
        ] {
            assert!(!icon_flips(&name, Direction::Rtl));
        }
    }

    #[test]
    fn theme_bidi_wrap_isolates_a_run_of_each_kind() {
        // The name is older than the switch to embeddings; plan summaries cite it. Embeddings, not isolates: DirectWrite ignores U+2066 .. U+2069 (docs/GPUI.md limit 2), so none may be written.
        assert_eq!(bidi_wrap("v26.12", Run::Ltr), "\u{202A}v26.12\u{202C}");
        assert_eq!(bidi_wrap("نص", Run::Rtl), "\u{202B}نص\u{202C}");
        assert_eq!(bidi_wrap("x", Run::FirstStrong), "\u{202A}x\u{202C}");
        assert_eq!(bidi_wrap("نص", Run::FirstStrong), "\u{202B}نص\u{202C}");
        assert_eq!(bidi_wrap("", Run::Ltr), "\u{202A}\u{202C}");
        // The run kind decides, not the text: an English sentence can be set right to left and the other way round.
        assert_eq!(bidi_wrap("x", Run::Rtl), "\u{202B}x\u{202C}");
        assert_eq!(bidi_wrap("נ", Run::Ltr), "\u{202A}נ\u{202C}");
        for run in [Run::Rtl, Run::Ltr, Run::FirstStrong] {
            assert!(
                !bidi_wrap("a نص", run).contains(['\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}']),
                "{run:?}"
            );
        }
    }

    #[test]
    fn theme_a_first_strong_run_takes_the_direction_of_its_first_letter() {
        let rtl = |text: &str| bidi_wrap(text, Run::FirstStrong).starts_with(super::RLE);
        // The first letter decides; digits, spaces and punctuation before it do not.
        assert!(rtl("שלום Rain"));
        assert!(!rtl("Rain שלום"));
        assert!(rtl("2 (سلام)"));
        assert!(!rtl("100 MB"));
        // A text without a letter is left to right, like a first-strong isolate without a strong character.
        assert!(!rtl("100"));
        assert!(!rtl(""));
        assert!(!rtl("٣٤ ..."));
        // Each end of the right-to-left ranges with its left-to-right neighbour: Armenian (L) before Hebrew, Arabic
        // Extended-A (AL) before Devanagari (L), Armenian ligatures (L) before the Hebrew presentation forms, the Arabic
        // presentation forms B (AL) before the fullwidth Latin letters (L), and the supplementary planes: Phoenician (R)
        // against Deseret (L), Adlam (R) against Latin mathematical letters (L).
        assert!(!rtl("\u{0586}"));
        assert!(rtl("\u{05D0}"));
        assert!(rtl("\u{08A0}"));
        assert!(!rtl("\u{0904}"));
        assert!(!rtl("\u{FB17}"));
        assert!(rtl("\u{FB1D}"));
        assert!(rtl("\u{FEFC}"));
        assert!(!rtl("\u{FF21}"));
        assert!(rtl("\u{10900}"));
        assert!(!rtl("\u{10400}"));
        assert!(rtl("\u{1E900}"));
        assert!(!rtl("\u{1D400}"));
    }

    #[test]
    fn theme_bidi_controls_in_a_value_are_dropped_before_it_is_isolated() {
        // A pop inside a value would end its run early; an override would reverse what follows.
        let hostile = "a\u{2069}b\u{202E}c\u{2066}d\u{200F}e\u{061C}f\u{202C}g\u{202B}h";
        assert_eq!(strip_bidi_controls(hostile), "abcdefgh");
        assert_eq!(strip_bidi_controls("C:\\Users\\x"), "C:\\Users\\x");
    }

    #[test]
    fn theme_a_text_of_a_theme_is_drawn_in_its_own_direction_in_every_language() {
        // The language of the Portal does not matter: the text decides, by its first letter.
        for code in ["en", "ar"] {
            speak(code);
            assert_eq!(
                own_direction("שלום עולם 2").as_ref(),
                "\u{202B}שלום עולם 2\u{202C}",
                "{code}"
            );
            assert_eq!(own_direction("Rain 2").as_ref(), "\u{202A}Rain 2\u{202C}", "{code}");
            // A title is not trusted: a control it carries cannot close its run early or turn the text around.
            assert_eq!(
                own_direction("a\u{202C}b\u{202E}c\u{2069}").as_ref(),
                "\u{202A}abc\u{202C}",
                "{code}"
            );
        }
        speak("en");
    }

    /// The real text system of Windows (DirectWrite through GPUI, the path a line of the release Portal takes) given each
    /// General page sentence of Arabic and Hebrew as `tr` returns it: the sentence reads from the right, its first letter
    /// at the right end, and its final period at the left end, after the last word (docs/GPUI.md limit 2, the A2 capture
    /// against an Edge reference). With the isolates U+2066 .. U+2069 DirectWrite drew the period at the right end and the
    /// parts of a sentence around a Latin word ("Sucrose") in left-to-right order. Windows only: the platform of the other
    /// systems needs a display, and their text systems were not measured.
    #[cfg(target_os = "windows")]
    #[test]
    fn rtl_the_windows_text_system_draws_a_sentence_from_the_right_with_its_period_at_the_left() {
        use gpui_kit::{FontRun, font};
        let text_system = gpui_kit::platform::current_platform(false).text_system();
        let font_id = text_system
            .font_id(&font("Segoe UI"))
            .expect("Segoe UI is a font of every Windows");
        for locale in ["ar", "he"] {
            speak(locale);
            for key in [
                "Portal.GeneralSettingPage.ApplicationLanguage.Description",
                "Portal.GeneralSettingPage.ApplicationStartup.Description",
                "Portal.GeneralSettingPage.ApplicationStartup.LegacyEntry",
                "Portal.GeneralSettingPage.NotifyIcon.Description",
            ] {
                let text = crate::i18n::tr(key);
                let layout = text_system.layout_line(
                    &text,
                    px(20.),
                    &[FontRun {
                        len: text.len(),
                        font_id,
                    }],
                );
                let x_of = |index: usize| {
                    layout
                        .runs
                        .iter()
                        .flat_map(|run| run.glyphs.iter())
                        .find(|glyph| glyph.index == index)
                        .map(|glyph| glyph.position.x)
                };
                let letters: Vec<_> = text
                    .char_indices()
                    .filter(|(_, character)| character.is_alphabetic())
                    .filter_map(|(index, _)| x_of(index))
                    .collect();
                let first = text
                    .char_indices()
                    .find(|(_, character)| character.is_alphabetic())
                    .and_then(|(index, _)| x_of(index))
                    .unwrap_or_else(|| panic!("{locale} {key}: no glyph for the first letter of {text:?}"));
                let period = text
                    .rfind('.')
                    .and_then(x_of)
                    .unwrap_or_else(|| panic!("{locale} {key}: no glyph for the final period of {text:?}"));
                assert!(
                    letters.iter().all(|x| period < *x),
                    "{locale} {key}: the period at {period:?} is not left of every letter {letters:?}"
                );
                assert!(
                    letters.iter().all(|x| first >= *x),
                    "{locale} {key}: the first letter at {first:?} is not the rightmost letter {letters:?}"
                );
            }
        }
        speak("en");
    }

    /// The real text system of Windows given the Startup and NotifyIcon descriptions of the General page as `tr` returns
    /// them (12 px like a settings row's description), wrapped at three widths: the first painted line holds the first
    /// letter, each painted line goes on where the one above it ends, the last one holds the final period, and the
    /// right-to-left letters of each line read from the right, in Arabic and Hebrew as in English (docs/GPUI.md limit 8,
    /// the Startup capture against an Edge reference). gpui-pre 0.3.16 as published cuts the one-line layout from its
    /// left edge, so a right-to-left sentence put its end on the first line and filled its lines from the end; the root
    /// `[patch.crates-io]` takes gpui-pre from a fork that carries Zed PR #67197, which wraps it in reading order (D-059).
    /// A gpui-kit upgrade that drops that patch for a gpui-pre without the fix fails here. Windows only, like the test
    /// above.
    #[cfg(target_os = "windows")]
    #[test]
    fn rtl_the_windows_text_system_wraps_a_sentence_with_its_first_words_on_the_first_line() {
        use gpui_kit::{Pixels, TextRun, TextSystem, WindowTextSystem, font, hsla};
        use std::sync::Arc;
        let platform = gpui_kit::platform::current_platform(false);
        let text_system = WindowTextSystem::new(Arc::new(TextSystem::new(platform.text_system())));
        for locale in ["en", "ar", "he"] {
            speak(locale);
            for key in [
                "Portal.GeneralSettingPage.ApplicationStartup.Description",
                "Portal.GeneralSettingPage.NotifyIcon.Description",
            ] {
                let text = crate::i18n::tr(key);
                let run = TextRun {
                    len: text.len(),
                    font: font("Segoe UI"),
                    color: hsla(0., 0., 0., 1.),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let runs = std::slice::from_ref(&run);
                let first_letter = text
                    .char_indices()
                    .find(|(_, character)| character.is_alphabetic())
                    .map(|(index, _)| index)
                    .unwrap_or_else(|| panic!("{locale} {key}: no letter in {text:?}"));
                let period = text
                    .rfind('.')
                    .unwrap_or_else(|| panic!("{locale} {key}: no final period in {text:?}"));
                let rtl_letter_at = |index: usize| text[index..].chars().next().is_some_and(super::is_rtl_letter);
                let one_line = text_system.layout_line(&text, px(12.), runs, None).width;
                for fraction in [0.75, 0.55, 0.4] {
                    let wrap = one_line * fraction;
                    let shaped = text_system
                        .shape_text(text.clone(), px(12.), runs, Some(wrap), None)
                        .expect("the text system shapes a sentence");
                    let line = &shaped[0];
                    // The glyphs of each painted line (index into the text, x), split where `paint_line` moves down.
                    let mut painted: Vec<Vec<(usize, Pixels)>> = vec![Vec::new()];
                    let mut boundaries = line.wrap_boundaries.iter().peekable();
                    for (run_ix, glyph_run) in line.unwrapped_layout.runs.iter().enumerate() {
                        for (glyph_ix, glyph) in glyph_run.glyphs.iter().enumerate() {
                            if boundaries
                                .next_if(|boundary| boundary.run_ix == run_ix && boundary.glyph_ix == glyph_ix)
                                .is_some()
                            {
                                painted.push(Vec::new());
                            }
                            painted
                                .last_mut()
                                .expect("painted starts with one line")
                                .push((glyph.index, glyph.position.x));
                        }
                    }
                    let lines: Vec<String> = painted
                        .iter()
                        .map(|glyphs| {
                            let mut indices: Vec<usize> = glyphs.iter().map(|(index, _)| *index).collect();
                            indices.sort_unstable();
                            indices.dedup();
                            indices
                                .iter()
                                .filter_map(|index| text[*index..].chars().next())
                                .collect()
                        })
                        .collect();
                    let what = format!("{locale} {key} wrapped at {wrap:?}, painted lines {lines:?}");
                    assert!(painted.len() > 1, "{what}: the sentence did not wrap");
                    assert!(
                        painted[0].iter().any(|(index, _)| *index == first_letter),
                        "{what}: the first painted line does not hold the first letter"
                    );
                    assert!(
                        painted
                            .last()
                            .is_some_and(|glyphs| glyphs.iter().any(|(index, _)| *index == period)),
                        "{what}: the last painted line does not hold the final period"
                    );
                    for (above, below) in painted.iter().zip(painted.iter().skip(1)) {
                        let end = above.iter().map(|(index, _)| *index).max();
                        let start = below.iter().map(|(index, _)| *index).min();
                        assert!(
                            end < start,
                            "{what}: a painted line starts at byte {start:?}, before the line above it ends ({end:?})"
                        );
                    }
                    for glyphs in &painted {
                        let mut letters: Vec<(usize, Pixels)> = glyphs
                            .iter()
                            .copied()
                            .filter(|(index, _)| rtl_letter_at(*index))
                            .collect();
                        letters.sort_by_key(|(index, _)| *index);
                        if let (Some(first), Some(last)) = (letters.first(), letters.last())
                            && first.0 != last.0
                        {
                            assert!(
                                first.1 > last.1,
                                "{what}: in a painted line the first right-to-left letter (x {:?}) is not right of the \
                                 last one (x {:?})",
                                first.1,
                                last.1
                            );
                        }
                    }
                }
            }
        }
        speak("en");
    }

    /// Where the letters and the final period of a text stand when the real text system of Windows lays it out (Segoe UI,
    /// 20 px, glyph x by index), as the period tests of this module read them.
    #[cfg(target_os = "windows")]
    pub(crate) struct Marks {
        /// The x of the first letter.
        pub first: gpui_kit::Pixels,
        /// The x of the final period.
        pub period: gpui_kit::Pixels,
        /// The x of every letter.
        pub letters: Vec<gpui_kit::Pixels>,
    }

    /// The x of the glyph of every byte index of `text` that has one, on the real text system of Windows (Segoe UI, 20 px,
    /// one line): what the period tests of this module read.
    #[cfg(target_os = "windows")]
    pub(crate) fn glyph_xs(text: &str) -> Vec<(usize, gpui_kit::Pixels)> {
        use gpui_kit::{FontRun, font};
        let text_system = gpui_kit::platform::current_platform(false).text_system();
        let font_id = text_system
            .font_id(&font("Segoe UI"))
            .expect("Segoe UI is a font of every Windows");
        let layout = text_system.layout_line(
            text,
            px(20.),
            &[FontRun {
                len: text.len(),
                font_id,
            }],
        );
        layout
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter())
            .map(|glyph| (glyph.index, glyph.position.x))
            .collect()
    }

    /// The [`Marks`] of `text`; panics when the text has no letter or no period.
    #[cfg(target_os = "windows")]
    pub(crate) fn marks_of(text: &str) -> Marks {
        let glyphs = glyph_xs(text);
        let x_of = |index: usize| glyphs.iter().find(|(at, _)| *at == index).map(|(_, x)| *x);
        let letters: Vec<_> = text
            .char_indices()
            .filter(|(_, character)| character.is_alphabetic())
            .filter_map(|(index, _)| x_of(index))
            .collect();
        let first = text
            .char_indices()
            .find(|(_, character)| character.is_alphabetic())
            .and_then(|(index, _)| x_of(index))
            .unwrap_or_else(|| panic!("no glyph for the first letter of {text:?}"));
        let period = text
            .rfind('.')
            .and_then(x_of)
            .unwrap_or_else(|| panic!("no glyph for the final period of {text:?}"));
        Marks { first, period, letters }
    }

    /// The four General page sentences the period tests use.
    #[cfg(target_os = "windows")]
    const PERIOD_KEYS: [&str; 4] = [
        "Portal.GeneralSettingPage.ApplicationLanguage.Description",
        "Portal.GeneralSettingPage.ApplicationStartup.Description",
        "Portal.GeneralSettingPage.ApplicationStartup.LegacyEntry",
        "Portal.GeneralSettingPage.NotifyIcon.Description",
    ];

    /// The texts the tooltip helpers recorded since `test_log::start`.
    fn recorded(key: &str) -> Vec<String> {
        test_log::take()
            .into_iter()
            .filter(|(logged, _)| logged == key)
            .map(|(_, text)| text)
            .collect()
    }

    #[test]
    fn tooltip_alignment_follows_the_ui_for_portal_texts_and_the_text_for_theme_texts() {
        use super::{TOOLTIP_MAX_WIDTH, own_direction_tip, text_tip};
        assert_eq!(TOOLTIP_MAX_WIDTH, 260.0);
        const ARABIC: &str =
            "\u{0645}\u{0631}\u{062D}\u{0628}\u{0627} \u{0628}\u{0627}\u{0644}\u{0639}\u{0627}\u{0644}\u{0645}.";
        const ENGLISH: &str = "Rain on the window.";
        for (code, ui_right) in [("en", false), ("tr", false), ("ar", true), ("he", true)] {
            speak(code);
            let edge = |right: bool| Some(if right { TextAlign::Right } else { TextAlign::Left });
            test_log::start();
            let mut portal = text_tip("Sucrose");
            assert_eq!(portal.style().text.text_align, edge(ui_right), "{code}: a Portal text");
            assert_eq!(portal.style().max_size.width, Some(px(260.).into()), "{code}");
            let mut arabic = own_direction_tip(ARABIC);
            assert_eq!(
                arabic.style().text.text_align,
                edge(true),
                "{code}: an Arabic theme text"
            );
            assert_eq!(arabic.style().max_size.width, Some(px(260.).into()), "{code}");
            let mut english = own_direction_tip(ENGLISH);
            assert_eq!(
                english.style().text.text_align,
                edge(false),
                "{code}: an English theme text"
            );
            assert_eq!(english.style().max_size.width, Some(px(260.).into()), "{code}");
            assert_eq!(
                recorded("tooltip"),
                vec![
                    "Sucrose".to_owned(),
                    format!("\u{202B}{ARABIC}\u{202C}"),
                    format!("\u{202A}{ENGLISH}\u{202C}"),
                ],
                "{code}"
            );
        }
        speak("en");
    }

    /// The box GPUI paints for a tooltip, the real text system of Windows under the Sucrose theme, as the release Portal
    /// builds it. Windows only, like the period tests.
    #[cfg(target_os = "windows")]
    mod hover {
        use std::rc::Rc;

        use gpui_kit::base::Root;
        use gpui_kit::{
            AnyView, App, AppContext as _, Context, InteractiveElement as _, IntoElement, Modifiers,
            ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, TestAppContext, TextRun,
            VisualTestContext, Window, div, font, hsla, point, px, rgb,
        };

        /// The color a test gives the tooltip to find its box among the painted quads.
        pub const MARKER: u32 = 0x00FF_00FF;

        type Build = Rc<dyn Fn(&mut Window, &mut App) -> AnyView>;

        struct Host {
            tip: Build,
        }

        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let tip = self.tip.clone();
                div().size_full().child(
                    div()
                        .id("tip-trigger")
                        .absolute()
                        .left(px(10.))
                        .top(px(10.))
                        .w(px(100.))
                        .h(px(30.))
                        .tooltip(move |window, cx| tip(window, cx)),
                )
            }
        }

        /// A test context over the real text system of Windows, with the Sucrose theme applied.
        pub fn context(cx: &mut TestAppContext) -> TestAppContext {
            let cx = TestAppContext::build_with_text_system(
                cx.dispatcher.clone(),
                None,
                gpui_kit::platform::current_platform(false).text_system(),
            );
            cx.update(|cx| {
                gpui_kit::init(cx);
                super::super::install(cx);
                super::super::change(
                    sucrose_core::settings::ThemeMode::Light,
                    gpui_kit::WindowAppearance::Light,
                    cx,
                );
            });
            cx
        }

        /// A window of `cx` with a trigger whose tooltip is `tip`, the pointer resting on the trigger, and the window.
        pub fn rest(
            cx: &mut TestAppContext,
            tip: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
        ) -> &mut VisualTestContext {
            let tip: Build = Rc::new(tip);
            let (_, window) = cx.add_window_view(|window, cx| {
                let view = cx.new(|_| Host { tip });
                Root::new(view, window, cx)
            });
            window.run_until_parked();
            window.update(|window, cx| _ = window.draw(cx));
            window.simulate_mouse_move(point(px(50.), px(25.)), None, Modifiers::none());
            window.executor().advance_clock(std::time::Duration::from_secs(1));
            window.run_until_parked();
            window.update(|window, cx| {
                window.refresh();
                _ = window.draw(cx);
            });
            window
        }

        /// The size in pixels of the painted box of the tooltip `tip` builds (it must carry the [`MARKER`] background).
        pub fn painted_box(window: &mut VisualTestContext) -> (f32, f32) {
            window.update(|window, _| {
                let marker: gpui_kit::Background = rgb(MARKER).into();
                let scale = window.scale_factor();
                let quad = window
                    .painted_quads()
                    .into_iter()
                    .find(|quad| quad.background == marker)
                    .expect("the tooltip is painted");
                (quad.bounds.size.width.0 / scale, quad.bounds.size.height.0 / scale)
            })
        }

        /// The text size of a tooltip (`text_sm`, 0.875 rem) and the run that styles `text` in the theme's font.
        pub fn tooltip_text(window: &mut VisualTestContext, text: &str) -> (gpui_kit::Pixels, TextRun) {
            window.update(|window, cx| {
                use gpui_kit::component::ActiveTheme as _;
                (
                    window.rem_size() * 0.875,
                    TextRun {
                        len: text.len(),
                        font: font(cx.theme().font_family.clone()),
                        color: hsla(0., 0., 0., 1.),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    },
                )
            })
        }

        /// The width of `text` on one line in the tooltip's font.
        pub fn one_line_width(window: &mut VisualTestContext, text: &str) -> f32 {
            let (size, run) = tooltip_text(window, text);
            window.update(|window, _| {
                window
                    .text_system()
                    .layout_line(text, size, std::slice::from_ref(&run), None)
                    .width
                    .into()
            })
        }

        /// The painted lines of `text` wrapped at `width` by the window's text system: their number and the width of the
        /// widest one (the distance between the glyphs where each line starts).
        pub fn lines_at(window: &mut VisualTestContext, text: &str, width: f32) -> (usize, f32) {
            let (size, run) = tooltip_text(window, text);
            window.update(|window, _| {
                let shaped = window
                    .text_system()
                    .shape_text(
                        text.to_owned().into(),
                        size,
                        std::slice::from_ref(&run),
                        Some(px(width)),
                        None,
                    )
                    .expect("the text system shapes the text");
                let mut lines = 0;
                let mut widest = 0_f32;
                for line in &shaped {
                    let mut starts = vec![0_f32];
                    for boundary in &line.wrap_boundaries {
                        let glyph = &line.unwrapped_layout.runs[boundary.run_ix].glyphs[boundary.glyph_ix];
                        starts.push(glyph.position.x.into());
                    }
                    starts.push(line.unwrapped_layout.width.into());
                    lines += starts.len() - 1;
                    widest = starts.windows(2).map(|pair| pair[1] - pair[0]).fold(widest, f32::max);
                }
                (lines, widest)
            })
        }
    }

    /// Text tooltips are at most 260 px wide on GPUI's real Windows text system: the long Startup description wraps onto
    /// several lines in English, Arabic and Korean (the languages of the maintainer's checks), and a short text stays one
    /// line (G-05-3b).
    #[cfg(target_os = "windows")]
    #[gpui_kit::test]
    fn tooltip_text_wraps_at_260_px_on_the_windows_text_system(cx: &mut TestAppContext) {
        use super::text_tip;
        let mut cx = hover::context(cx);
        let marker = || gpui_kit::rgb(hover::MARKER);
        speak("en");
        let window = hover::rest(&mut cx, move |window, cx| {
            text_tip("Sucrose").bg(marker()).build(window, cx)
        });
        let (short_width, short_height) = hover::painted_box(window);
        assert!(
            short_width < 260.,
            "a short text is narrower than the limit: {short_width}"
        );
        for locale in ["en", "ar", "ko"] {
            speak(locale);
            let text = crate::i18n::tr("Portal.GeneralSettingPage.ApplicationStartup.Description");
            let window = hover::rest(&mut cx, {
                let text = text.clone();
                move |window, cx| text_tip(text.clone()).bg(marker()).build(window, cx)
            });
            let one_line = hover::one_line_width(window, &text);
            assert!(
                one_line > 260.,
                "{locale}: the text is wider than the limit on one line: {one_line}"
            );
            let (width, height) = hover::painted_box(window);
            assert!((width - 260.).abs() < 0.5, "{locale}: the box is {width} px wide");
            assert!(
                // The box has padding and a border around its lines, so two lines are less than twice a one-line box.
                height > short_height * 1.5,
                "{locale}: the box {height} px high is not several lines (one line {short_height} px)"
            );
        }
        speak("en");
    }

    /// A word longer than the line is broken so every character stays inside the box (maintainer 2026-12-08, "Tamamı
    /// görünsün"): GPUI takes the glyph where the width is crossed when no break candidate exists. The box is 260 px wide
    /// and as high as the lines the window's text system gives the text at the box's inner width; a clipped or
    /// overflowing word would leave a one-line box. Windows only.
    #[cfg(target_os = "windows")]
    #[gpui_kit::test]
    fn tooltip_breaks_a_word_longer_than_the_line_on_the_windows_text_system(cx: &mut TestAppContext) {
        use super::text_tip;
        let mut cx = hover::context(cx);
        let marker = || gpui_kit::rgb(hover::MARKER);
        speak("en");
        let window = hover::rest(&mut cx, move |window, cx| {
            text_tip("Sucrose").bg(marker()).build(window, cx)
        });
        let (short_width, one_line_height) = hover::painted_box(window);
        let inner = 260. - (short_width - hover::one_line_width(window, "Sucrose"));
        // The line height, from a text that wraps at the same width: the high box less the one line, per extra line.
        let reference =
            "A sentence of ordinary words that wraps onto several lines of a tooltip of two hundred and sixty pixels.";
        let window = hover::rest(&mut cx, move |window, cx| {
            text_tip(reference).bg(marker()).build(window, cx)
        });
        let (_, reference_height) = hover::painted_box(window);
        let (reference_lines, _) = hover::lines_at(window, reference, inner);
        assert!(reference_lines > 2, "the reference wraps: {reference_lines}");
        let line_height = (reference_height - one_line_height) / (reference_lines - 1) as f32;
        let long_word = "abcdefghij".repeat(13);
        let path = "C:\\Users\\someone\\AppData\\Roaming\\Sucrose\\Library\\a-theme-folder-with-a-long-name\\Backgrounds\\wallpaper-1920x1080.mp4";
        let url = "https://example.invalid/themes/some-long-theme-name/download/archive/a-very-long-file-name-without-spaces.zip?token=abcdefghijklmnopqrstuvwxyz0123456789";
        for text in [long_word.as_str(), path, url] {
            let window = hover::rest(&mut cx, {
                let text = text.to_owned();
                move |window, cx| text_tip(text.clone()).bg(marker()).build(window, cx)
            });
            let one_line = hover::one_line_width(window, text);
            assert!(
                one_line > 520.,
                "{text}: the text is more than twice the line wide on one line: {one_line}"
            );
            let (width, height) = hover::painted_box(window);
            assert!((width - 260.).abs() < 0.5, "{text}: the box is {width} px wide");
            let (lines, widest) = hover::lines_at(window, text, inner);
            assert!(
                lines as f32 >= (one_line / inner).ceil(),
                "{text}: {lines} lines hold {one_line} px at {inner} px"
            );
            assert!(
                widest <= inner + 0.5,
                "{text}: a line is {widest} px wide, the inner width is {inner}"
            );
            let expected = one_line_height + (lines - 1) as f32 * line_height;
            assert!(
                (height - expected).abs() < 1.5,
                "{text}: the box is {height} px high, {lines} lines should give {expected}"
            );
        }
    }

    /// The labels of the component tooltips (a Button's `.tooltip(label)`, marked `// tooltip: <key>` at the call site) are
    /// measured in the 25 languages: gpui-component builds `Tooltip::new(label)` for them with no width, so a label must fit
    /// in the 260 px of [`TOOLTIP_MAX_WIDTH`] on one line, or the call site moves to `text_tooltip` (G-05-3b). The box is the
    /// one GPUI paints on the real text system of Windows (the native tooltip path; the managed overlay the components use
    /// places the same view, but no test opens it). Windows only.
    #[cfg(target_os = "windows")]
    #[gpui_kit::test]
    fn component_tooltip_labels_fit_in_260_px_in_every_language(cx: &mut TestAppContext) {
        use super::{TOOLTIP_MAX_WIDTH, Tooltip};
        let keys = component_tooltip_keys();
        assert!(keys.len() >= 13, "the markers name at least 13 keys: {keys:?}");
        let mut cx = hover::context(cx);
        let mut too_wide = Vec::new();
        let mut measured = 0;
        for language in sucrose_core::language::ALL {
            speak(language.locale());
            for key in &keys {
                let label = crate::i18n::tr(key);
                let window = hover::rest(&mut cx, move |window, cx| {
                    Tooltip::new(label.clone())
                        .bg(gpui_kit::rgb(hover::MARKER))
                        .build(window, cx)
                });
                let (width, _) = hover::painted_box(window);
                measured += 1;
                if width > TOOLTIP_MAX_WIDTH + 0.5 {
                    too_wide.push(format!("{} {key}: {width} px", language.locale()));
                }
            }
        }
        speak("en");
        assert_eq!(measured, keys.len() * 25, "every key was measured in every language");
        assert!(
            too_wide.is_empty(),
            "component tooltip labels wider than {TOOLTIP_MAX_WIDTH} px (move the call site to text_tooltip):\n{}",
            too_wide.join("\n")
        );
    }

    /// The text a theme file holds (plain), in the tooltip `own_direction_tip` builds: the period stands left of every
    /// letter and the first letter is the rightmost, on the real text system of Windows; the plain text puts the period at
    /// the right end, which is the gap (UAT G-05-3a, debug session rtl-tooltip-period-wrong-end). Windows only.
    #[cfg(target_os = "windows")]
    #[test]
    fn rtl_a_theme_text_tooltip_draws_its_period_at_the_left_on_the_windows_text_system() {
        for locale in ["ar", "he"] {
            speak(locale);
            for key in PERIOD_KEYS {
                let plain = crate::i18n::tr_plain(key);
                let marks = marks_of(&plain);
                assert!(
                    marks.letters.iter().all(|x| marks.period > *x),
                    "{locale} {key}: the plain period at {:?} is not right of every letter",
                    marks.period
                );
                test_log::start();
                drop(super::own_direction_tip(&plain));
                let drawn = recorded("tooltip").pop().expect("the helper recorded its text");
                assert!(
                    drawn.starts_with('\u{202B}') && drawn.ends_with('\u{202C}'),
                    "{drawn:?}"
                );
                let marks = marks_of(&drawn);
                assert!(
                    marks.letters.iter().all(|x| marks.period < *x),
                    "{locale} {key}: the period at {:?} is not left of every letter {:?}",
                    marks.period,
                    marks.letters
                );
                assert!(
                    marks.letters.iter().all(|x| marks.first >= *x),
                    "{locale} {key}: the first letter at {:?} is not the rightmost {:?}",
                    marks.first,
                    marks.letters
                );
            }
        }
        speak("en");
    }

    /// The mark of a line that is physical on purpose: the monitor canvas of Display Preferences and image gradients show
    /// physical facts and never mirror (UI-SPEC Mirroring).
    const PHYSICAL_MARKER: &str = "// rtl: physical";

    /// Whether `rest` is a call of the form `(...` or `_suffix(...`: what follows the name of a style call.
    fn call_with_suffix(rest: &str) -> bool {
        if rest.starts_with('(') {
            return true;
        }
        let Some(tail) = rest.strip_prefix('_') else {
            return false;
        };
        let length: usize = tail
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
            .map(char::len_utf8)
            .sum();
        length > 0 && tail[length..].starts_with('(')
    }

    /// Whether `rest`, the text right after a dot, starts a call that names a physical edge: padding or margin of the
    /// left or right, a position from the left or right (a suffix, or an argument: a rectangle's `left()` and `right()`
    /// getters have none), a left or right border, or a rounded left or right side.
    fn physical_edge_call(rest: &str) -> bool {
        let mut chars = rest.chars();
        let (first, second) = (chars.next(), chars.next());
        if matches!(first, Some('p' | 'm')) && matches!(second, Some('l' | 'r')) && call_with_suffix(&rest[2..]) {
            return true;
        }
        if let Some(tail) = rest.strip_prefix("left").or_else(|| rest.strip_prefix("right")) {
            if tail.starts_with('_') && call_with_suffix(tail) {
                return true;
            }
            if tail.starts_with('(') && !tail.starts_with("()") {
                return true;
            }
        }
        if let Some(tail) = rest.strip_prefix("border_l").or_else(|| rest.strip_prefix("border_r"))
            && call_with_suffix(tail)
        {
            return true;
        }
        if let Some(tail) = rest.strip_prefix("rounded_") {
            let mut chars = tail.chars();
            let side = match chars.next() {
                Some('t' | 'b') => chars.next(),
                other => other,
            };
            let consumed = tail.len() - chars.as_str().len();
            return matches!(side, Some('l' | 'r')) && call_with_suffix(&tail[consumed..]);
        }
        false
    }

    /// The lines of `source` that call a physical edge or a bare `h_flex()`, with their numbers. A line that ends in
    /// [`PHYSICAL_MARKER`] and a comment line are not looked at.
    fn physical_lines(source: &str) -> Vec<(usize, &str)> {
        source
            .lines()
            .enumerate()
            .filter(|(_, line)| {
                let trimmed = line.trim();
                if trimmed.starts_with("//") || trimmed.ends_with(PHYSICAL_MARKER) {
                    return false;
                }
                let bare_row = line.match_indices("h_flex()").any(|(at, _)| {
                    !line[..at]
                        .chars()
                        .next_back()
                        .is_some_and(|before| before.is_ascii_alphanumeric() || before == '_')
                });
                bare_row
                    || line
                        .match_indices('.')
                        .any(|(at, _)| physical_edge_call(&line[at + 1..]))
            })
            .map(|(number, line)| (number + 1, line))
            .collect()
    }

    /// The lines of `source` that build a dialog footer in place with `DialogFooter::new()`, with their numbers. Every
    /// footer comes from `dialogs::footer()`: gpui-component's own footer moves the primary action to the left end in a
    /// right-to-left language (UI-SPEC Mirroring wants it at the start edge, the right). A comment line is not looked at.
    fn own_footer_lines(source: &str) -> Vec<(usize, &str)> {
        source
            .lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().starts_with("//") && line.contains("DialogFooter::new()"))
            .map(|(number, line)| (number + 1, line))
            .collect()
    }

    /// The names of the six icons that point sideways: the ones [`icon_flips`] answers for.
    const DIRECTIONAL_ICONS: [&str; 6] = [
        "ArrowLeft",
        "ArrowRight",
        "ChevronLeft",
        "ChevronRight",
        "Search",
        "RotateCcw",
    ];

    /// The lines of `source` that name one of the six directional icons anywhere but as the argument of `flip_icon(`,
    /// with their numbers. The name is taken whole (`IconName::SearchX` is another icon). A comment line is not looked at.
    fn unflipped_icon_lines(source: &str) -> Vec<(usize, &str)> {
        const PREFIX: &str = "IconName::";
        source
            .lines()
            .enumerate()
            .filter(|(_, line)| {
                !line.trim().starts_with("//")
                    && line.match_indices(PREFIX).any(|(at, _)| {
                        let name = &line[at + PREFIX.len()..];
                        let length: usize = name
                            .chars()
                            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                            .map(char::len_utf8)
                            .sum();
                        DIRECTIONAL_ICONS.contains(&&name[..length]) && !line[..at].ends_with("flip_icon(")
                    })
            })
            .map(|(number, line)| (number + 1, line))
            .collect()
    }

    #[test]
    fn theme_guard_sees_a_directional_icon_that_is_not_built_through_flip_icon() {
        for hit in [
            ".icon(IconName::RotateCcw)",
            "Icon::new(IconName::Search)",
            ".prefix(Icon::new(IconName::ChevronRight).small())",
            "let back = IconName::ArrowLeft;",
            ".icon(theme::flip_icon(IconName::ArrowLeft)).child(IconName::ArrowRight)",
        ] {
            assert_eq!(
                unflipped_icon_lines(hit).len(),
                1,
                "{hit} shows a directional icon as it is"
            );
        }
        for pass in [
            ".icon(theme::flip_icon(IconName::ArrowLeft))",
            ".icon(crate::theme::flip_icon(IconName::RotateCcw))",
            ".prefix(theme::flip_icon(IconName::Search).small())",
            "Icon::new(IconName::SearchX)",
            ".icon(IconName::RefreshCw)",
            ".icon(IconName::ChevronDown)",
            "// .icon(IconName::RotateCcw) in a comment",
        ] {
            assert!(unflipped_icon_lines(pass).is_empty(), "{pass} needs no flip_icon");
        }
    }

    #[test]
    fn theme_guard_sees_the_physical_calls_it_names_and_only_those() {
        for hit in [
            ".pl(px(1.))",
            ".pr_2()",
            ".ml_auto()",
            ".mr(px(3.))",
            ".pl_4()",
            ".left_0()",
            ".right_1()",
            ".left(px(2.))",
            ".right(right)",
            ".border_l_1()",
            ".border_r(px(1.))",
            ".rounded_tl_md()",
            ".rounded_r()",
            ".rounded_bl(px(1.))",
            ".rounded_l_lg()",
            "h_flex()",
            "let row = gpui_kit::h_flex().w_full();",
        ] {
            assert_eq!(physical_lines(hit).len(), 1, "{hit} is physical");
        }
        for pass in [
            "bounds.right()",
            "rect.left() + px(1.)",
            ".px_4()",
            ".pb_1()",
            ".mt_2()",
            ".max_w(px(1.))",
            ".min_w_0()",
            ".rounded_lg()",
            ".rounded_full()",
            ".rounded(px(8.))",
            ".rounded_t(px(8.))",
            ".border_1()",
            ".border_color(x)",
            ".border_t_1()",
            ".prefix(x)",
            ".plain(x)",
            "v_flex()",
            "theme::row()",
            "my_h_flex()",
            ".pad_start(px(1.))",
            ".inset_end(px(1.))",
            ".justify_flex_end()",
            "// .pl(px(1.)) in a comment",
            ".pr_2() // rtl: physical",
            ".left(px(2.)) // rtl: physical",
        ] {
            assert!(physical_lines(pass).is_empty(), "{pass} is not a physical edge");
        }
        // A footer built in place is seen; the shared footer, an import and a comment are not.
        for hit in [
            "DialogFooter::new()",
            ".footer(DialogFooter::new().child(keep).child(confirm))",
            "let actions = dialog::DialogFooter::new();",
        ] {
            assert_eq!(own_footer_lines(hit).len(), 1, "{hit} builds a footer in place");
        }
        for pass in [
            ".footer(footer().child(keep).child(confirm))",
            ".footer(close_footer(label))",
            "dialog::DialogFooter,",
            "// DialogFooter::new() in a comment",
        ] {
            assert!(own_footer_lines(pass).is_empty(), "{pass} builds no footer in place");
        }
    }

    /// The Rust files under `dir`, depth first.
    pub(crate) fn rust_files(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("the source folder reads").flatten() {
            let path = entry.path();
            if path.is_dir() {
                rust_files(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }

    #[test]
    fn no_physical_edges_outside_the_allow_list() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rust_files(&source, &mut files);
        assert!(files.len() > 20, "the scan found the Portal sources");
        let mut hits = Vec::new();
        let mut footers = Vec::new();
        for file in files {
            let relative = file
                .strip_prefix(&source)
                .expect("under the source folder")
                .to_string_lossy()
                .replace('\\', "/");
            if relative == "theme.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&file).expect("a source file reads");
            // A footer built in place is looked for in every file, also in the ones 05-04 still converts: only
            // `dialogs::footer()` itself calls the component's footer.
            if relative != "dialogs/mod.rs" {
                for (number, line) in own_footer_lines(&text) {
                    footers.push(format!("{relative}:{number}: {}", line.trim()));
                }
            }
            for (number, line) in physical_lines(&text) {
                hits.push(format!("{relative}:{number}: {}", line.trim()));
            }
        }
        assert!(
            hits.is_empty(),
            "physical edges or bare h_flex() outside the allow list (use theme::row and the logical helpers, or mark the line `{PHYSICAL_MARKER}`):\n{}",
            hits.join("\n")
        );
        assert!(
            footers.is_empty(),
            "dialog footers built without dialogs::footer() (the primary action would move to the left end in a right-to-left language):\n{}",
            footers.join("\n")
        );
    }

    /// UI-SPEC Mirroring: the six directional icons flip in a right-to-left language, through one helper at the call
    /// site. The flip itself is private to the component's icon and no bounds test can see it, so the call sites are
    /// scanned: one of the six names anywhere in the Portal's own views but inside `flip_icon(` fails.
    #[test]
    fn no_directional_icon_outside_flip_icon() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rust_files(&source, &mut files);
        assert!(files.len() > 20, "the scan found the Portal sources");
        let mut hits = Vec::new();
        for file in files {
            let relative = file
                .strip_prefix(&source)
                .expect("under the source folder")
                .to_string_lossy()
                .replace('\\', "/");
            // This file names the six icons to say which ones flip.
            if relative == "theme.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&file).expect("a source file reads");
            for (number, line) in unflipped_icon_lines(&text) {
                hits.push(format!("{relative}:{number}: {}", line.trim()));
            }
        }
        assert!(
            hits.is_empty(),
            "directional icons built without theme::flip_icon (they would not mirror in Arabic and Hebrew):\n{}",
            hits.join("\n")
        );
    }

    /// The helpers that build a text tooltip with its width, alignment and direction of its own (05-34).
    const TOOLTIP_HELPERS: [&str; 4] = [
        "text_tooltip(",
        "text_tip(",
        "own_direction_tooltip(",
        "own_direction_tip(",
    ];

    /// The line comment that allows a component's own tooltip (gpui-component's Button or Checkbox `.tooltip(label)`, which takes a
    /// string and has no width): `// tooltip: <key> [<key> ...]` names the translation keys of its label, at the end of the
    /// `.tooltip(` line or alone on the line above it.
    const TOOLTIP_MARKER: &str = "// tooltip:";

    /// `line` without its trailing line comment (a `//` after a colon, as in a URL, is not a comment).
    fn code_of(line: &str) -> &str {
        let mut from = 0;
        while let Some(found) = line[from..].find("//") {
            let at = from + found;
            if !line[..at].ends_with(':') {
                return &line[..at];
            }
            from = at + 2;
        }
        line
    }

    /// The keys of the marker that belongs to line `at` of `lines`: a trailing marker comment on it, or a comment line
    /// of the marker alone directly above it. Empty when there is none or it names no key.
    fn marker_keys_of(lines: &[&str], at: usize) -> Vec<String> {
        let own = lines[at].find(TOOLTIP_MARKER).map(|start| &lines[at][start..]);
        let above = (at > 0)
            .then(|| lines[at - 1].trim())
            .filter(|line| line.starts_with(TOOLTIP_MARKER));
        own.or(above)
            .map(|marker| {
                marker[TOOLTIP_MARKER.len()..]
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The text of the argument of the `.tooltip(` call whose argument starts at byte `column` of line `at`, up to the
    /// matching closing parenthesis, across lines; comments are left out and the parentheses inside a string do not count.
    fn tooltip_argument(lines: &[&str], at: usize, column: usize) -> String {
        let mut depth = 1_usize;
        let mut argument = String::new();
        let mut in_string = false;
        let mut escaped = false;
        for (number, line) in lines.iter().enumerate().skip(at) {
            if number > at && line.trim().starts_with("//") {
                continue;
            }
            let code = code_of(line);
            let code = if number == at { &code[column..] } else { code };
            for character in code.chars() {
                if in_string {
                    argument.push(character);
                    if escaped {
                        escaped = false;
                    } else if character == '\\' {
                        escaped = true;
                    } else if character == '"' {
                        in_string = false;
                    }
                    continue;
                }
                match character {
                    '"' => in_string = true,
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            return argument;
                        }
                    }
                    _ => {}
                }
                argument.push(character);
            }
            argument.push('\n');
        }
        argument
    }

    /// The lines of `text` (1-based, a comment line is not looked at) that build a text tooltip in place: gpui-component's
    /// `Tooltip` used or imported, or a `.tooltip(` call with an argument that builds through none of the [`TOOLTIP_HELPERS`] and
    /// carries no marker naming a key. A call without an argument (`reason.tooltip()`) is a method of the Portal, not a tooltip.
    fn plain_tooltip_lines(text: &str) -> Vec<(usize, &str)> {
        const CALL: &str = ".tooltip(";
        let lines: Vec<&str> = text.lines().collect();
        let mut found = Vec::new();
        for (at, line) in lines.iter().enumerate() {
            if line.trim().starts_with("//") {
                continue;
            }
            let code = code_of(line);
            let component = code.contains("Tooltip::") || code.contains("tooltip::Tooltip");
            let plain = code.match_indices(CALL).any(|(column, _)| {
                let argument = tooltip_argument(&lines, at, column + CALL.len());
                !argument.trim().is_empty()
                    && !TOOLTIP_HELPERS.iter().any(|helper| argument.contains(helper))
                    && marker_keys_of(&lines, at).is_empty()
            });
            if component || plain {
                found.push((at + 1, *line));
            }
        }
        found
    }

    /// The keys of every marker of `text`, in order: the markers that belong to a `.tooltip(` line.
    fn tooltip_marker_keys(text: &str) -> Vec<String> {
        let lines: Vec<&str> = text.lines().collect();
        lines
            .iter()
            .enumerate()
            .filter(|(_, line)| !line.trim().starts_with("//") && code_of(line).contains(".tooltip("))
            .flat_map(|(at, _)| marker_keys_of(&lines, at))
            .collect()
    }

    /// The marked keys of the Portal's views (every source but this file), each once, sorted.
    fn component_tooltip_keys() -> Vec<String> {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rust_files(&source, &mut files);
        let mut keys = Vec::new();
        for file in files {
            if file
                .strip_prefix(&source)
                .is_ok_and(|relative| relative == std::path::Path::new("theme.rs"))
            {
                continue;
            }
            let text = std::fs::read_to_string(&file).expect("a source file reads");
            keys.extend(tooltip_marker_keys(&text));
        }
        keys.sort();
        keys.dedup();
        keys
    }

    #[test]
    fn tooltip_scan_flags_plain_tooltips_and_reads_the_markers() {
        for hit in [
            "let tip = Tooltip::new(text);",
            "use gpui_component::tooltip::Tooltip;",
            ".tooltip(|window, cx| Tooltip::new(x).build(window, cx))",
            ".tooltip(help)",
            ".tooltip(label.clone())",
            ".tooltip(label.clone()) // tooltip:",
            "// tooltip:\n.tooltip(label.clone())",
            ".tooltip(move |window, cx| {\n    note();\n    plain(x).build(window, cx)\n})",
        ] {
            assert_eq!(
                plain_tooltip_lines(hit).len(),
                1,
                "{hit:?} is a tooltip built in place or without a measured label"
            );
        }
        let source = "fn a() {}\n\
            let one = x\n\
            .tooltip(help)\n\
            .tooltip(text_tooltip(y));\n";
        assert_eq!(plain_tooltip_lines(source), vec![(3, ".tooltip(help)")]);
        for pass in [
            ".tooltip(text_tooltip(x))",
            ".tooltip(own_direction_tooltip(&help))",
            ".tooltip(move |window, cx| {\n    note();\n    text_tip(x).build(window, cx)\n})",
            ".tooltip(move |window, cx| {\n    // a comment line with ) in it\n    own_direction_tip(&x).build(window, cx)\n})",
            ".tooltip(back_tip.clone()) // tooltip: Portal.MainWindow.MenuBackTip",
            "// tooltip: Portal.MainWindow.MenuBackTip\n.tooltip(back_tip.clone())",
            ".tooltip(toggle_tip.clone()) // tooltip: Portal.MainWindow.MenuLightTip Portal.MainWindow.MenuDarkTip",
            "let reason = DisabledReason::Selected.tooltip();",
            "reason.tooltip().as_ref()",
            "// .tooltip(help) in a comment",
            "/// builds Tooltip::new in a doc comment",
            "let url = \"https://example.invalid\"; .tooltip(text_tooltip(url))",
        ] {
            assert!(
                plain_tooltip_lines(pass).is_empty(),
                "{pass:?} builds its tooltip through a helper or carries a marker"
            );
        }
        let marked = ".tooltip(a) // tooltip: One.Key\n\
            // tooltip: Two.Key Three.Key\n\
            .tooltip(b)\n\
            .tooltip(text_tooltip(c))\n\
            // tooltip: Four.Key\n\
            let no_call = 1;\n\
            // .tooltip(d) // tooltip: Five.Key\n";
        assert_eq!(
            tooltip_marker_keys(marked),
            vec!["One.Key", "Two.Key", "Three.Key"],
            "the keys of the markers of a tooltip line, in order"
        );
    }

    /// Every text tooltip of the Portal is built through [`text_tooltip`] or one of its three siblings, which give it the width of
    /// 260 px, the alignment and the direction (G-05-3a, G-05-3b). A plain tooltip is not told by any bounds test, so the
    /// call sites are scanned, like the directional icons: gpui-component's `Tooltip` used outside this file, or a
    /// `.tooltip(` call that builds through none of the helpers, fails. A component's own tooltip with a short translated
    /// label (a Button's `.tooltip(label)`) is allowed with a marker naming the key of the label; the width test measures
    /// every marked key in the 25 languages.
    #[test]
    fn no_text_tooltip_outside_theme_text_tip() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rust_files(&source, &mut files);
        assert!(files.len() > 20, "the scan found the Portal sources");
        let mut hits = Vec::new();
        for file in files {
            let relative = file
                .strip_prefix(&source)
                .expect("under the source folder")
                .to_string_lossy()
                .replace('\\', "/");
            // This file builds the helpers and names the markers.
            if relative == "theme.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&file).expect("a source file reads");
            for (number, line) in plain_tooltip_lines(&text) {
                hits.push(format!("{relative}:{number}: {}", line.trim()));
            }
        }
        assert!(
            hits.is_empty(),
            "text tooltips built in place (use theme::text_tooltip, or own_direction_tooltip for a theme text; a component's own tooltip with a short translated label needs `{TOOLTIP_MARKER} <key>`):\n{}",
            hits.join("\n")
        );
        let keys = component_tooltip_keys();
        assert!(keys.len() >= 13, "the markers name at least 13 keys: {keys:?}");
        speak("en");
        for key in &keys {
            assert_ne!(
                crate::i18n::tr(key).as_ref(),
                key.as_str(),
                "{key}: a marker names a key the English locale does not resolve"
            );
        }
    }

    #[test]
    fn theme_file_parses_as_a_gpui_component_theme_set() {
        let set: gpui_kit::component::ThemeSet = serde_json::from_str(SUCROSE_THEMES).expect("a ThemeSet");
        assert_eq!(set.themes.len(), 2);
    }
}
