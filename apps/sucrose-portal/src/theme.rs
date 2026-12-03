//! The Portal's theme: the Sucrose `ThemeConfig` (light and dark), the stored theme mode (Light, Dark or System, D-21)
//! and the window backdrop (D-22).
//!
//! The colors come from the embedded `themes/sucrose.json`; they are never edited through `Theme::global_mut`, because a
//! direct edit does not reach the components that read semantic tokens (docs/GPUI.md). There is no theme folder and
//! no watcher (D-008): the file is parsed once at start.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Theme, ThemeMode as ThemeShade, ThemeRegistry, h_flex};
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

/// The warning colors of the theme on screen: the fill and border are the `warning.background` and `warning.border` of the
/// theme file's editor-style group (light and dark), the icon is one of two fixed values. Every use reads them here.
pub fn warning_colors(cx: &App) -> WarningColors {
    let theme = cx.theme();
    let status = &theme.highlight_theme.style.status;
    let icon = if theme.is_dark() {
        WARNING_ICON_DARK
    } else {
        WARNING_ICON_LIGHT
    };
    WarningColors {
        background: status.warning_background(cx),
        border: status.warning_border(cx),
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
/// directional icons builds it through this, so no screen decides on its own.
pub fn flip_icon(name: IconName) -> Icon {
    let flip = icon_flips(&name, direction());
    let icon = Icon::new(name);
    if flip {
        icon.transform(Transformation::scale(size(-1., 1.)))
    } else {
        icon
    }
}

/// What a text run is isolated as inside a sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Run {
    /// A right-to-left run (a sentence of an RTL language).
    Rtl,
    /// A left-to-right run (an English fallback, a number, a path).
    Ltr,
    /// The direction of the first strong character (a value of unknown direction, such as a theme title).
    FirstStrong,
}

/// The Unicode isolates: right-to-left, left-to-right and first-strong isolate, and the pop that closes any of them.
const RLI: char = '\u{2067}';
const LRI: char = '\u{2066}';
const FSI: char = '\u{2068}';
const PDI: char = '\u{2069}';

/// Whether `character` is a bidirectional control: a mark, an embedding, an override or an isolate.
fn is_bidi_control(character: char) -> bool {
    matches!(character, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// `text` without the bidirectional controls it carries. A value that comes from a theme file or the file system is
/// cleaned with this before it is isolated, so it cannot close the isolate early or reorder the sentence around it (T-05-04).
pub fn strip_bidi_controls(text: &str) -> String {
    text.chars().filter(|character| !is_bidi_control(*character)).collect()
}

/// `text` as one isolated run of the given kind (Unicode isolates, U+2066 .. U+2069): the surrounding sentence does not
/// reorder it and it does not reorder the sentence.
pub fn bidi_wrap(text: &str, run: Run) -> String {
    let open = match run {
        Run::Rtl => RLI,
        Run::Ltr => LRI,
        Run::FirstStrong => FSI,
    };
    let mut wrapped = String::with_capacity(text.len() + 6);
    wrapped.push(open);
    wrapped.push_str(text);
    wrapped.push(PDI);
    wrapped
}

#[cfg(test)]
mod tests {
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
        DARK_NAME, LIGHT_NAME, Run, SUCROSE_THEMES, WARNING_ICON_DARK, WARNING_ICON_LIGHT, appearance,
        appearance_steps, apply_root_fill, backdrop_active, bidi_wrap, direction, effective_dark_for, icon_flips,
        page_alpha, root_fill, row, strip_bidi_controls,
    };
    use crate::i18n::test_log;
    use gpui_kit::FlexDirection;
    use gpui_kit::assets::IconName;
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
        assert_eq!(bidi_wrap("v26.12", Run::Ltr), "\u{2066}v26.12\u{2069}");
        assert_eq!(bidi_wrap("نص", Run::Rtl), "\u{2067}نص\u{2069}");
        assert_eq!(bidi_wrap("x", Run::FirstStrong), "\u{2068}x\u{2069}");
        assert_eq!(bidi_wrap("", Run::Ltr), "\u{2066}\u{2069}");
    }

    #[test]
    fn theme_bidi_controls_in_a_value_are_dropped_before_it_is_isolated() {
        // An isolate closer inside a value would end the isolate early; an override would reverse what follows.
        let hostile = "a\u{2069}b\u{202E}c\u{2066}d\u{200F}e\u{061C}f";
        assert_eq!(strip_bidi_controls(hostile), "abcdef");
        assert_eq!(strip_bidi_controls("C:\\Users\\x"), "C:\\Users\\x");
    }

    #[test]
    fn theme_file_parses_as_a_gpui_component_theme_set() {
        let set: gpui_kit::component::ThemeSet = serde_json::from_str(SUCROSE_THEMES).expect("a ThemeSet");
        assert_eq!(set.themes.len(), 2);
    }
}
