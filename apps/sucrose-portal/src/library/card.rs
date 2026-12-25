//! One theme card (UI-SPEC E2): the cover-fit thumbnail, the title strip and the newer-version pill.

use std::{rc::Rc, sync::Arc};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme, Icon, Sizable, Theme, menu::ContextMenuExt as _, skeleton::Skeleton, spinner::Spinner,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use sucrose_core::{
    library::{Compatibility, LibraryTheme},
    settings::{DisplayScreenType, EngineType, RuleCondition},
    theme::WallpaperType,
};
use sucrose_ipc::portal::{
    DisplayView, EngineReportView, PortalRequest, PortalSettings, RuleState, RuntimeState, SettingChange,
};

use super::{
    layout::{Arrow, CARD_HEIGHT},
    menu::{MenuActions, MenuSpec, card_menu, render_more},
};
use crate::{
    i18n::{composed_line, tr, tr_count_with, tr_with},
    ipc::ServiceLink,
    settings::performance::rule_keys,
    theme::{Mirror as _, own_direction, own_direction_tooltip, text_tooltip},
};

/// Height of the strip with the title and the description.
const STRIP_HEIGHT: f32 = 56.0;

/// What the card shows where the thumbnail goes.
pub enum Thumb {
    /// The decoded thumbnail.
    Ready(Arc<RenderImage>),
    /// Wanted and waiting for its decode: the animated skeleton.
    Loading,
    /// Not requested: the card is not near the view; a static fill, so it asks for no animation frames.
    Idle,
    /// It cannot be decoded.
    Failed,
}

/// What a click on a card does.
pub type UseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// What a click on the Customize icon of a card does: it opens the properties editor and never starts Use.
pub type CustomizeHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// What the pointer entering (`true`) or leaving (`false`) a card does.
pub type HoverHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// What an arrow key on a focused card does.
pub type ArrowHandler = Rc<dyn Fn(Arrow, &mut Window, &mut App)>;

/// Everything one card needs to draw itself.
pub struct CardData {
    /// Position in the sorted list, for element ids.
    pub index: usize,
    /// The title to show.
    pub title: SharedString,
    /// The description to show, when the theme has one.
    pub description: Option<SharedString>,
    /// The thumbnail state.
    pub thumb: Thumb,
    /// Whether the theme was made for a newer Sucrose.
    pub needs_newer_app: bool,
    /// Whether this theme is the selected one and the wallpaper plays (the "Selected" pill).
    pub selected: bool,
    /// Where the theme plays now, one pill each right of the Selected pill (UI-SPEC E6); decoration, never a button.
    pub badges: Vec<Badge>,
    /// Whether a Use request for this theme is in flight (the spinner).
    pub pending: bool,
    /// Whether Use works on this card, and when it does not, why (the hand cursor, the hover ring and the tooltip).
    pub state: CardUse,
    /// The card's focus handle: a tab stop, so the keyboard reaches disabled cards too.
    pub focus: FocusHandle,
    /// What a click, or Enter and Space on the focused card, does; it checks again whether Use is allowed.
    pub on_use: UseHandler,
    /// What an arrow key does: moves focus to the neighboring card.
    pub on_arrow: ArrowHandler,
    /// The animated preview that plays on this card, shown above the thumbnail. It is painted with the element id
    /// `("library-card-preview", index)`: the id is what makes GPUI advance the frames of a multi-frame image.
    pub preview: Option<Arc<RenderImage>>,
    /// Whether the strip hides while the preview plays (`LibraryPreviewHide`).
    pub preview_hide: bool,
    /// What the pointer entering or leaving the card does (the hover preview).
    pub on_hover: HoverHandler,
    /// What the Customize icon does; `None` on a card that has no properties to edit, which draws no icon.
    pub customize: Option<CustomizeHandler>,
    /// What the card menu's Review Theme and Show in Folder do. `None` gives a card with no menu and no More button.
    pub menu: Option<MenuActions>,
}

/// The most monitor badges a card draws before the rest collapse into one "+N" badge (UI-SPEC Library card).
pub const MAX_MONITOR_BADGES: usize = 2;

/// One badge on a card: where the theme plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Badge {
    /// The theme plays on the monitor with this number.
    Monitor(u8),
    /// The theme plays on every monitor (Span and Duplicate).
    All,
    /// The numbers of the monitors beyond [`MAX_MONITOR_BADGES`], behind one "+N" badge.
    More(Vec<u8>),
}

/// The badges of the card of `folder`: one per connected monitor that plays it now, at most [`MAX_MONITOR_BADGES`], then
/// `More`; one `All` in Span and Duplicate, where the single wallpaper covers every monitor; none when it does not play.
pub fn monitor_badges(folder: &str, displays: &[DisplayView], mode: DisplayScreenType) -> Vec<Badge> {
    let mut numbers = displays
        .iter()
        .filter(|display| display.connected && display.running && display.theme.as_deref() == Some(folder))
        .map(|display| display.number);
    let Some(first) = numbers.next() else {
        return Vec::new();
    };
    if mode != DisplayScreenType::PerDisplay {
        return vec![Badge::All];
    }
    let mut badges = vec![Badge::Monitor(first)];
    let mut rest = Vec::new();
    for number in numbers {
        if badges.len() < MAX_MONITOR_BADGES {
            badges.push(Badge::Monitor(number));
        } else {
            rest.push(number);
        }
    }
    if !rest.is_empty() {
        badges.push(Badge::More(rest));
    }
    badges
}

impl Badge {
    /// What the pill shows next to the Monitor icon: the monitor number, "All" or "+N".
    pub fn text(&self) -> SharedString {
        match self {
            Self::Monitor(number) => SharedString::from(number.to_string()),
            Self::All => tr("Portal.LibraryCard.MonitorBadgeAllLabel"),
            Self::More(rest) => SharedString::from(format!("+{}", rest.len())),
        }
    }

    /// The accessible description of the badge; the tooltip of the "+N" badge, which lists the monitors it stands for.
    pub fn description(&self) -> SharedString {
        match self {
            Self::Monitor(number) => tr_with("Portal.LibraryCard.MonitorBadge", &[("number", &number.to_string())]),
            Self::All => tr("Portal.LibraryCard.MonitorBadgeAll"),
            Self::More(rest) => {
                let list = rest.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
                tr_count_with("Portal.LibraryCard.MonitorBadgeMore", rest.len(), &[("list", &list)])
            }
        }
    }

    /// Whether the pill starts with the Monitor icon ("+N" is text only).
    fn has_icon(&self) -> bool {
        !matches!(self, Self::More(_))
    }
}

/// Whether the title strip shows: it hides only while a preview plays and `LibraryPreviewHide` is on (LIB-06).
pub fn strip_visible(preview_playing: bool, preview_hide: bool) -> bool {
    !(preview_playing && preview_hide)
}

/// Why Use is unavailable on a card (UI-SPEC: Use disabled reasons).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisabledReason {
    /// The service is not connected.
    Unavailable,
    /// The theme was made for a newer Sucrose (LIB-08, D-18).
    NewerVersion,
    /// No slice of this build plays the theme's type yet (D-31): the service's report does not list it as supported.
    UnsupportedType,
    /// The type is supported but no installed engine can play it now (UI-SPEC reason 4).
    NoEngine,
    /// The theme is the selected one and the wallpaper plays.
    Selected,
    /// A performance rule paused the wallpaper (D-23); the condition is the first match the service names (D-27).
    Paused(Option<RuleCondition>),
    /// A performance rule closed the wallpaper (D-23); the condition is the first match the service names (D-27).
    Closed(Option<RuleCondition>),
    /// The library is being moved to another folder (LIB-09); the service refuses Use until it ends.
    Moving,
}

impl DisabledReason {
    /// The tooltip and the accessible description of a disabled card.
    pub fn tooltip(self) -> SharedString {
        match self {
            Self::Unavailable => use_with("Portal.Connection.Unavailable"),
            Self::NewerVersion => tr("Portal.LibraryCard.VersionTip"),
            Self::UnsupportedType => tr("Portal.LibraryCard.UnsupportedType"),
            Self::NoEngine => tr("Portal.LibraryCard.NoEngine"),
            Self::Selected => use_with("Portal.LibraryCard.Selected"),
            Self::Paused(condition) => by_rule("Portal.LibraryCard.PausedBy", "Portal.LibraryCard.Paused", condition),
            Self::Closed(condition) => by_rule("Portal.LibraryCard.ClosedBy", "Portal.LibraryCard.Closed", condition),
            Self::Moving => tr("Portal.GeneralSettingPage.PrivateLibrary.LibraryLocation.Move"),
        }
    }
}

impl DisabledReason {
    /// The label of the menu item Use while it is unavailable: "Use" and the legacy suffix of the reason (Selected,
    /// Incompatible, Closed, Paused, Unavailable). The reason in full is the item's tooltip ([`Self::tooltip`]).
    pub fn menu_label(self) -> SharedString {
        match self {
            Self::Unavailable | Self::UnsupportedType | Self::NoEngine | Self::Moving => {
                use_with("Portal.Connection.Unavailable")
            }
            Self::NewerVersion => use_with("Portal.LibraryCard.Incompatible"),
            Self::Selected => use_with("Portal.LibraryCard.Selected"),
            Self::Paused(_) => use_with("Portal.LibraryCard.Paused"),
            Self::Closed(_) => use_with("Portal.LibraryCard.Closed"),
        }
    }
}

/// "Use (<state>): <condition>" for a card a rule disables; "Use (<state>)" while the service names no condition. The
/// condition is the localized title of its Performance row, the same words the tray and the banner use. The sentence of
/// the key has no word of its own, so in a right-to-left language it is one right-to-left run (`i18n::tr_with`).
fn by_rule(by_key: &str, state_key: &str, condition: Option<RuleCondition>) -> SharedString {
    match condition {
        Some(condition) => tr_with(
            by_key,
            &[
                ("use", &tr("Portal.LibraryCard.MenuUse")),
                ("state", &tr(state_key)),
                ("condition", &tr(rule_keys(condition).0)),
            ],
        ),
        None => use_with(state_key),
    }
}

/// "Use (<reason>)" from the text of `reason_key`. The two texts are one line: in a right-to-left language it is one run,
/// or "Use" would stand at the left of its reason.
fn use_with(reason_key: &str) -> SharedString {
    SharedString::from(composed_line(&format!(
        "{} ({})",
        tr("Portal.LibraryCard.MenuUse"),
        tr(reason_key)
    )))
}

/// Whether a click on a card applies its theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardUse {
    /// A click sends Use.
    Enabled,
    /// A click does nothing, for this reason.
    Disabled(DisabledReason),
}

impl CardUse {
    /// Whether a click sends Use.
    pub fn is_enabled(self) -> bool {
        matches!(self, Self::Enabled)
    }
}

/// Whether Use works on `theme` now, in the priority of the UI-SPEC: no connection, a library move, a newer theme, a type the
/// service's `engines` report does not support, a supported type no installed engine plays, the theme that plays already,
/// then a fullscreen rule. Until the report arrives nothing can be used. A selected theme that does not run can be used again.
pub fn use_state(
    theme: &LibraryTheme,
    runtime: Option<&RuntimeState>,
    engines: Option<&EngineReportView>,
    connected: bool,
) -> CardUse {
    if !connected {
        return CardUse::Disabled(DisabledReason::Unavailable);
    }
    // The library is on its way to another folder: nothing in it can be used until the move ends.
    if runtime.is_some_and(|runtime| runtime.library_moving) {
        return CardUse::Disabled(DisabledReason::Moving);
    }
    if matches!(theme.compatibility, Compatibility::NeedsNewerApp { .. }) {
        return CardUse::Disabled(DisabledReason::NewerVersion);
    }
    // Which types play is the service's word, never the Portal's (UI-SPEC: never hard-codes what is playable).
    let Some(engines) = engines else {
        return CardUse::Disabled(DisabledReason::Unavailable);
    };
    if !engines.supported.contains(&theme.info.kind) {
        return CardUse::Disabled(DisabledReason::UnsupportedType);
    }
    if !engines.playable.contains(&theme.info.kind) {
        return CardUse::Disabled(DisabledReason::NoEngine);
    }
    let Some(runtime) = runtime else {
        return CardUse::Enabled;
    };
    if runtime.running && runtime.selected.as_deref() == Some(&theme.folder) {
        return CardUse::Disabled(DisabledReason::Selected);
    }
    match runtime.rule {
        RuleState::None => CardUse::Enabled,
        RuleState::Paused => CardUse::Disabled(DisabledReason::Paused(runtime.rule_condition)),
        RuleState::Closed => CardUse::Disabled(DisabledReason::Closed(runtime.rule_condition)),
    }
}

/// The engines the settings choose for the wallpaper types that can have properties (the Application type has none).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineChoices {
    /// The engine of Gif wallpapers.
    pub gif: EngineType,
    /// The engine of Url wallpapers.
    pub url: EngineType,
    /// The engine of Web wallpapers.
    pub web: EngineType,
    /// The engine of Video wallpapers.
    pub video: EngineType,
    /// The engine of YouTube wallpapers.
    pub youtube: EngineType,
}

impl EngineChoices {
    /// The choices the service reported.
    pub fn from_portal(settings: &PortalSettings) -> Self {
        Self {
            gif: settings.gif_engine,
            url: settings.url_engine,
            web: settings.web_engine,
            video: settings.video_engine,
            youtube: settings.youtube_engine,
        }
    }

    /// Follows a setting the service applied; any other change leaves the choices as they are.
    pub fn apply(&mut self, change: &SettingChange) {
        match change {
            SettingChange::GifEngine(engine) => self.gif = *engine,
            SettingChange::UrlEngine(engine) => self.url = *engine,
            SettingChange::WebEngine(engine) => self.web = *engine,
            SettingChange::VideoEngine(engine) => self.video = *engine,
            SettingChange::YouTubeEngine(engine) => self.youtube = *engine,
            _ => {}
        }
    }

    /// The engine the settings choose for `kind`; none for a type without a choice.
    fn of(&self, kind: WallpaperType) -> Option<EngineType> {
        match kind {
            WallpaperType::Gif => Some(self.gif),
            WallpaperType::Url => Some(self.url),
            WallpaperType::Web => Some(self.web),
            WallpaperType::Video => Some(self.video),
            WallpaperType::YouTube => Some(self.youtube),
            WallpaperType::Application => None,
        }
    }
}

/// Whether a theme of `kind` has properties to edit, so Customize is offered (D-19: the legacy enable rule, extended by D-06):
/// every Web and Url theme (a theme's own set, or the Sucrose mute and volume set), every YouTube theme, and a Gif or Video
/// theme whose engine in effect has a property set (mpv, libVLC, WebView2 or CEF). The engine in effect is the fallback the service
/// runs now, else the configured engine; a Gif on the built-in renderer and every Application theme have none. The service
/// still decides which set applies when the editor opens (it answers a theme without one with the empty state).
pub fn customizable(kind: WallpaperType, choices: &EngineChoices, engines: Option<&EngineReportView>) -> bool {
    let Some(configured) = choices.of(kind) else {
        return false;
    };
    match kind {
        WallpaperType::Web | WallpaperType::Url | WallpaperType::YouTube => true,
        WallpaperType::Gif | WallpaperType::Video => {
            let running = engines
                .and_then(|report| report.fallbacks.iter().find(|fallback| fallback.kind == kind))
                .map(|fallback| fallback.playing);
            matches!(
                running.unwrap_or(configured),
                EngineType::MpvPlayerLive
                    | EngineType::VlcPlayerLive
                    | EngineType::WebViewLive
                    | EngineType::CefSharpLive
            )
        }
        WallpaperType::Application => false,
    }
}

/// Asks the service to make `folder` the wallpaper (D-11): the Portal changes nothing itself and waits for the broadcast.
pub fn send_use(link: &ServiceLink, folder: &str) {
    link.send(PortalRequest::Use {
        folder: folder.to_owned(),
    });
}

/// The card for `data`, `width` wide.
pub fn render_card(data: CardData, width: Pixels, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let index = data.index;
    let on_use = Rc::clone(&data.on_use);
    let on_arrow = Rc::clone(&data.on_arrow);
    let on_hover = Rc::clone(&data.on_hover);
    let group = SharedString::from(format!("library-card-group-{index}"));
    // The top end cluster, from the end inward (UI-SPEC Library card): the More button (8 px inset, 32 px), the Customize icon
    // (32 px) and the red incompatible pill, which sits next to the icon when both show.
    let has_customize = data.customize.is_some();
    let pill_end = if has_customize {
        AFTER_MORE + CONTROL
    } else {
        AFTER_MORE
    };
    let menu_customize = data.customize.clone();
    let customize = data
        .customize
        .map(|on_customize| render_customize(index, px(AFTER_MORE), group.clone(), on_customize));
    // The start cluster never overlaps the end cluster: it gets the card width minus the end cluster minus 24 px.
    let end_cluster = pill_end + if data.needs_newer_app { NEWER_PILL } else { 0. };
    let start_width = (f32::from(width) - end_cluster - 24.).max(0.);
    let menu_spec = data.menu.map(|actions| {
        Rc::new(MenuSpec {
            index,
            state: data.state,
            on_use: Rc::clone(&data.on_use),
            customize: menu_customize,
            actions,
        })
    });
    let more = menu_spec.as_ref().map(|spec| render_more(spec, group.clone()));
    let show_strip = strip_visible(data.preview.is_some(), data.preview_hide);
    let selected = data.selected;
    let badge_pills: Vec<Stateful<Div>> = data
        .badges
        .into_iter()
        .enumerate()
        .map(|(position, badge)| render_badge(index, position, badge))
        .collect();
    let label = data.title.clone();
    let enabled = data.state.is_enabled();
    let disabled_reason = match data.state {
        CardUse::Enabled => None,
        CardUse::Disabled(reason) => Some(reason.tooltip()),
    };
    let ring = theme.primary.opacity(0.55);
    let focus_ring = theme.primary;
    let layer = cover_layer(data.thumb, theme);
    // The strip sits on the image (see [`title_strip`]); the accessible label above keeps the plain title.
    let strip = title_strip(&data.title, data.description.as_ref(), Strip::Library(index));
    let card = div()
        .id(("library-card", index))
        .debug_selector(move || format!("library-card-{index}"))
        .group(group)
        .relative()
        .flex_none()
        .w(width)
        .h(px(CARD_HEIGHT))
        .rounded(px(8.))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .overflow_hidden()
        .track_focus(&data.focus)
        .focus_visible(move |style| style.border_2().border_color(focus_ring))
        .role(Role::Button)
        .aria_label(label)
        .when(enabled, |card| {
            // The 2 px accent ring at 55 % and the hand cursor only where Use is possible (UI-SPEC E2).
            card.cursor_pointer()
                .hover(move |style| style.border_2().border_color(ring))
        })
        .when_some(disabled_reason, |card, reason| {
            // A disabled card stays focusable and says why, as its tooltip and as its accessible description.
            card.aria_description(reason.clone())
                .tooltip(text_tooltip(reason.clone()))
        })
        // A click, and Enter or Space on the focused card (GPUI turns those into a click), are Use.
        .on_click(move |_, window, cx| on_use(window, cx))
        .on_hover(move |hovered, window, cx| on_hover(*hovered, window, cx))
        .on_key_down(move |event, window, cx| {
            if let Some(arrow) = Arrow::from_key(&event.keystroke.key) {
                cx.stop_propagation();
                on_arrow(arrow, window, cx);
            }
        })
        .child(layer)
        // The preview plays above the static thumbnail, which stays underneath.
        .when_some(data.preview, |card, image| {
            // The element id is what makes GPUI keep the frame index of a multi-frame image and request animation frames.
            card.child(
                img(image)
                    .id(("library-card-preview", index))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
        })
        .when(show_strip, |card| card.child(strip))
        // The Selected pill and, right of it with an 8 px gap, the monitor badges (UI-SPEC E6).
        .when(selected || !badge_pills.is_empty(), |card| {
            card.child(
                div()
                    .id(("library-card-pills", index))
                    .debug_selector(|| "card-pills".to_string())
                    .absolute()
                    .top_2()
                    .inset_start(px(8.))
                    .max_w(px(start_width))
                    .overflow_hidden()
                    .flex()
                    .row_dir()
                    .items_center()
                    .gap_2()
                    .when(selected, |row| {
                        row.child(
                            div()
                                .id(("library-card-selected", index))
                                .debug_selector(|| "card-selected".to_string())
                                .flex()
                                .row_dir()
                                .items_center()
                                .gap_1()
                                .h(px(24.))
                                .px_2()
                                .rounded_full()
                                .bg(theme.primary)
                                .text_color(theme.primary_foreground)
                                .text_size(px(12.))
                                .child(Icon::new(IconName::Check).with_size(px(14.)))
                                .child(tr("Portal.LibraryCard.Selected")),
                        )
                    })
                    .children(badge_pills),
            )
        })
        .when(data.pending, |card| {
            card.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(black().opacity(0.35))
                    .child(Spinner::new().with_size(px(28.)).color(theme.primary)),
            )
        })
        .when(data.needs_newer_app, |card| {
            card.child(
                div()
                    .id(("library-card-newer", index))
                    .debug_selector(|| "card-newer".to_string())
                    .absolute()
                    .top_2()
                    .inset_end(px(pill_end))
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(24.))
                    .px_2()
                    .rounded_full()
                    .bg(theme.danger)
                    .text_color(theme.danger_foreground)
                    .child(Icon::new(IconName::PackageX).with_size(px(14.)))
                    .tooltip(text_tooltip(tr("Portal.LibraryCard.VersionTip"))),
            )
        })
        .children(customize)
        .children(more);
    match menu_spec {
        // The menu opens on a right click at the pointer and, while the card has the focus, on Shift+F10 and the Menu key.
        Some(spec) => card
            .context_menu(move |menu, _, cx| card_menu(menu, &spec, cx))
            .into_any_element(),
        None => card.into_any_element(),
    }
}

/// How far from the end edge the control after the More button sits: the 8 px inset and the More button.
const AFTER_MORE: f32 = 8. + CONTROL;
/// The width of a 32 px control of the end cluster: the More button and the Customize icon.
const CONTROL: f32 = 32.;
/// The width of the red incompatible pill with its gap to the control beside it.
const NEWER_PILL: f32 = 38.;

/// The Customize icon: a 32 x 32 hit area at the top-right with a 28 px circle of black at 55 % and the white
/// SlidersHorizontal icon (an image-overlay exception to the theme tokens). It is drawn while the card is hovered and when it
/// has the keyboard focus itself, and its click is the icon's alone: the mouse press is consumed so the card never sees a
/// click and never starts Use.
fn render_customize(index: usize, right: Pixels, group: SharedString, on_customize: CustomizeHandler) -> Stateful<Div> {
    let label = tr("Portal.LibraryCard.MenuCustomize");
    let tip = label.clone();
    div()
        .id(("library-card-customize", index))
        .debug_selector(|| "card-customize".to_string())
        .absolute()
        .top(px(8.))
        .inset_end(right)
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .opacity(0.)
        .group_hover(group, |style| style.opacity(1.))
        .focus_visible(|style| style.opacity(1.))
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(label)
        .tooltip(text_tooltip(tip.clone()))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_customize(window, cx);
        })
        .child(
            div()
                .size(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(black().opacity(0.55))
                .child(
                    Icon::new(IconName::SlidersHorizontal)
                        .with_size(px(16.))
                        .text_color(white()),
                ),
        )
}

/// One monitor badge: a neutral pill (black at 55 % with white text, an image-overlay exception), 20 px high, with the
/// Monitor icon and the number, "All" or "+N". It is decoration with an accessible description and no click of its own,
/// so a click on it reaches the card; only the "+N" badge has a tooltip, which lists the monitors it stands for.
fn render_badge(card: usize, position: usize, badge: Badge) -> Stateful<Div> {
    let description = badge.description();
    let list = matches!(badge, Badge::More(_)).then(|| description.clone());
    div()
        // Up to MAX_MONITOR_BADGES + 1 badges per card, so card * 4 + position never repeats on a page.
        .id(("library-card-badge", card * 4 + position))
        .debug_selector(|| "card-badge".to_string())
        .flex()
        .row_dir()
        .items_center()
        .gap_1()
        .h(px(20.))
        .px_2()
        .rounded_full()
        .bg(black().opacity(0.55))
        .text_color(white())
        .text_size(px(12.))
        .role(Role::Image)
        .aria_label(description)
        .when(badge.has_icon(), |pill| {
            pill.child(Icon::new(IconName::Monitor).with_size(px(12.)))
        })
        .child(badge.text())
        .when_some(list, |pill, text| pill.tooltip(text_tooltip(text.clone())))
}

/// What fills a card where the thumbnail goes: the cover-fit image, the animated skeleton, the static fill or the failure
/// mark. The library card and the store card draw it the same way.
pub(crate) fn cover_layer(thumb: Thumb, theme: &Theme) -> AnyElement {
    match thumb {
        Thumb::Ready(image) => img(image)
            .absolute()
            .inset_0()
            .size_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        Thumb::Loading => Skeleton::new().absolute().inset_0().size_full().into_any_element(),
        Thumb::Idle => div()
            .absolute()
            .inset_0()
            .size_full()
            .bg(theme.skeleton)
            .into_any_element(),
        Thumb::Failed => div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.secondary)
            .child(
                Icon::new(IconName::ImageOff)
                    .with_size(px(28.))
                    .text_color(theme.muted_foreground),
            )
            .into_any_element(),
    }
}

/// Which card a strip belongs to, and the card's index: the index makes the element ids of the lines' tooltips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Strip {
    /// A store card.
    Store(usize),
    /// A library card.
    Library(usize),
}

impl Strip {
    /// The element id of the title line or, with `description`, the description line.
    fn id(self, description: bool) -> ElementId {
        let (prefix, index) = match self {
            Self::Store(index) => ("store-card", index),
            Self::Library(index) => ("library-card", index),
        };
        let name = if description { "description" } else { "title" };
        ElementId::from((SharedString::from(format!("{prefix}-{name}")), index))
    }
}

/// The strip at the bottom of a card: the title over the description, on a dark gradient (the colors are the image-overlay
/// exceptions of the UI-SPEC). It spans the whole width, so it has no start or end edge to mirror. The title and the
/// description are drawn in their own direction, whatever the language of the Portal (the legacy card did the same).
/// Both cards show the title and the description as tooltips, like the legacy cards (`LibraryCard.xaml.cs:87-101`,
/// `StoreCard.xaml.cs:492-506`): the same embedded text the line draws, in the direction of its own text and at most
/// 260 px wide (`own_direction_tooltip`), whether or not the line is cut. A card without a description has no
/// description line and so no tooltip for it.
pub(crate) fn title_strip(title: &SharedString, description: Option<&SharedString>, card: Strip) -> Div {
    let title_line = div()
        .w_full()
        .text_size(px(16.))
        .line_height(px(20.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(white())
        .truncate()
        .debug_selector(|| "card-strip-title".to_string())
        .child(own_direction(title))
        .id(card.id(false))
        .tooltip(own_direction_tooltip(title));
    let description_line = description.map(|description| {
        div()
            .w_full()
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(white().opacity(0.82))
            .truncate()
            .debug_selector(|| "card-strip-description".to_string())
            .child(own_direction(description))
            .id(card.id(true))
            .tooltip(own_direction_tooltip(description))
    });
    div()
        .absolute()
        .left_0() // rtl: physical
        .right_0() // rtl: physical
        .bottom_0()
        .text_start()
        .h(px(STRIP_HEIGHT))
        .flex()
        .flex_col()
        .justify_end()
        .overflow_hidden()
        .px_3()
        .py_2()
        .bg(linear_gradient(
            180.,
            linear_color_stop(black().opacity(0.30), 0.),
            linear_color_stop(black().opacity(0.75), 1.),
        ))
        .child(title_line)
        .children(description_line)
}

/// A card-sized placeholder for the grid that shows while the library is scanned.
pub fn render_skeleton_card(width: Pixels) -> impl IntoElement {
    Skeleton::new().flex_none().w(width).h(px(CARD_HEIGHT)).rounded(px(8.))
}

#[cfg(test)]
mod tests {
    // Not `use super::*`: the crate root glob-imports GPUI, whose `test` macro would shadow the built-in attribute.
    use super::{
        Badge, CardData, CardUse, DisabledReason, EngineChoices, Thumb, customizable, monitor_badges, render_card,
        strip_visible, use_state,
    };
    use gpui_kit::{
        Bounds, Context, FocusHandle, ImageSource, IntoElement, Modifiers, Pixels, Render, RenderImage, Styled as _,
        TestAppContext, VisualTestContext, Window, img, point, px,
    };
    use image::{Delay, Frame, Rgba, RgbaImage};
    use std::{cell::Cell, path::PathBuf, rc::Rc, sync::Arc, time::Duration};
    use sucrose_core::settings::{DisplayScreenType, EngineType, RuleCondition};
    use sucrose_core::{
        library::{Compatibility, LibraryTheme},
        theme::{SucroseInfo, WallpaperType},
        version::LegacyVersion,
    };
    use sucrose_ipc::portal::{
        DisplayView, EngineReportView, FallbackCauseView, FallbackView, RuleState, RuntimeState, SettingChange,
    };

    use crate::{i18n::test_log, settings::performance::rule_keys};

    fn theme(kind: WallpaperType, compatibility: Compatibility) -> LibraryTheme {
        LibraryTheme {
            folder: "Rain".to_owned(),
            dir: PathBuf::from("Rain"),
            info: SucroseInfo {
                app_version: LegacyVersion::default(),
                version: LegacyVersion::default(),
                title: "Rain".to_owned(),
                thumbnail: String::new(),
                preview: String::new(),
                description: String::new(),
                author: String::new(),
                license: None,
                contact: String::new(),
                kind,
                source: String::new(),
                tags: None,
                arguments: None,
                localization: None,
                extra: Default::default(),
            },
            thumbnail: PathBuf::new(),
            preview: PathBuf::new(),
            compatibility,
            created: None,
            modified: None,
            index: Vec::new(),
        }
    }

    fn video() -> LibraryTheme {
        theme(WallpaperType::Video, Compatibility::Compatible)
    }

    fn newer(kind: WallpaperType) -> LibraryTheme {
        theme(
            kind,
            Compatibility::NeedsNewerApp {
                required: LegacyVersion::new(99, 0, -1, -1),
            },
        )
    }

    fn runtime(selected: Option<&str>, running: bool, rule: RuleState) -> RuntimeState {
        RuntimeState {
            selected: selected.map(str::to_owned),
            running,
            rule,
            rule_condition: None,
            library_moving: false,
            tray_visible: true,
            running_engines: Vec::new(),
            displays: Vec::new(),
        }
    }

    /// The report of a machine where mpv and CEF are installed: Video and Web play.
    fn ready() -> EngineReportView {
        EngineReportView {
            engines: Vec::new(),
            supported: vec![WallpaperType::Video, WallpaperType::Web],
            playable: vec![WallpaperType::Video, WallpaperType::Web],
            offered: Vec::new(),
            fallbacks: Vec::new(),
        }
    }

    fn state(theme: &LibraryTheme, runtime: &RuntimeState, connected: bool) -> CardUse {
        use_state(theme, Some(runtime), Some(&ready()), connected)
    }

    /// The default choices of the service: mpv for Gif and Video, CEF for the web types.
    fn choices() -> EngineChoices {
        EngineChoices {
            gif: EngineType::MpvPlayerLive,
            url: EngineType::CefSharpLive,
            web: EngineType::CefSharpLive,
            video: EngineType::MpvPlayerLive,
            youtube: EngineType::CefSharpLive,
        }
    }

    fn fallback(kind: WallpaperType, configured: EngineType, playing: EngineType) -> EngineReportView {
        EngineReportView {
            fallbacks: vec![FallbackView {
                kind,
                configured,
                playing,
                notify: true,
                cause: FallbackCauseView::Unavailable,
            }],
            ..ready()
        }
    }

    #[test]
    fn customize_is_offered_for_every_web_url_and_youtube_theme_whatever_the_engine() {
        for kind in [WallpaperType::Web, WallpaperType::Url, WallpaperType::YouTube] {
            assert!(customizable(kind, &choices(), None), "{kind:?} before the report");
            assert!(customizable(kind, &choices(), Some(&ready())), "{kind:?}");
            let web_view = EngineChoices {
                web: EngineType::WebViewLive,
                url: EngineType::WebViewLive,
                youtube: EngineType::WebViewLive,
                ..choices()
            };
            assert!(customizable(kind, &web_view, Some(&ready())), "{kind:?} on WebView2");
        }
    }

    #[test]
    fn customize_for_a_gif_or_video_theme_follows_the_engine_in_effect() {
        for kind in [WallpaperType::Gif, WallpaperType::Video] {
            for engine in [
                EngineType::MpvPlayerLive,
                EngineType::VlcPlayerLive,
                EngineType::WebViewLive,
                EngineType::CefSharpLive,
            ] {
                let chosen = EngineChoices {
                    gif: engine,
                    video: engine,
                    ..choices()
                };
                assert!(customizable(kind, &chosen, Some(&ready())), "{kind:?} on {engine:?}");
            }
        }
        for engine in [EngineType::VexanaLive, EngineType::XavierLive] {
            let chosen = EngineChoices {
                gif: engine,
                ..choices()
            };
            assert!(
                !customizable(WallpaperType::Gif, &chosen, Some(&ready())),
                "a Gif on the built-in renderer has no properties ({engine:?})"
            );
        }
        let chosen = EngineChoices {
            video: EngineType::NebulaLive,
            ..choices()
        };
        assert!(
            !customizable(WallpaperType::Video, &chosen, Some(&ready())),
            "a Video on the OS video engine has no property set in this build"
        );
    }

    #[test]
    fn customize_follows_a_fallback_that_plays_libvlc_instead_of_the_configured_engine() {
        let report = fallback(WallpaperType::Video, EngineType::NebulaLive, EngineType::VlcPlayerLive);
        let chosen = EngineChoices {
            video: EngineType::NebulaLive,
            ..choices()
        };
        assert!(
            customizable(WallpaperType::Video, &chosen, Some(&report)),
            "libVLC plays now, so its set is edited"
        );
        let away = fallback(WallpaperType::Video, EngineType::VlcPlayerLive, EngineType::NebulaLive);
        let vlc = EngineChoices {
            video: EngineType::VlcPlayerLive,
            ..choices()
        };
        assert!(
            !customizable(WallpaperType::Video, &vlc, Some(&away)),
            "libVLC is configured but the OS video engine plays: no set"
        );
    }

    #[test]
    fn customize_is_never_offered_for_an_application_theme() {
        assert!(!customizable(WallpaperType::Application, &choices(), None));
        assert!(!customizable(WallpaperType::Application, &choices(), Some(&ready())));
    }

    #[test]
    fn a_gif_configured_for_mpv_that_plays_on_the_built_in_renderer_has_no_customize_until_mpv_is_back() {
        let report = fallback(WallpaperType::Gif, EngineType::MpvPlayerLive, EngineType::XavierLive);
        assert!(
            !customizable(WallpaperType::Gif, &choices(), Some(&report)),
            "mpv is missing: the fallback plays and has no set"
        );
        assert!(
            customizable(WallpaperType::Gif, &choices(), Some(&ready())),
            "the next engine report has no fallback: the icon returns"
        );
        let other = fallback(WallpaperType::Video, EngineType::MpvPlayerLive, EngineType::XavierLive);
        assert!(
            customizable(WallpaperType::Gif, &choices(), Some(&other)),
            "the fallback of another type does not count"
        );
    }

    #[test]
    fn a_fallback_to_an_engine_with_a_set_keeps_customize_and_a_built_in_choice_that_falls_back_to_one_gets_it() {
        let report = fallback(
            WallpaperType::Video,
            EngineType::MpvPlayerLive,
            EngineType::CefSharpLive,
        );
        assert!(customizable(WallpaperType::Video, &choices(), Some(&report)));
        let built_in = EngineChoices {
            gif: EngineType::VexanaLive,
            ..choices()
        };
        let report = fallback(WallpaperType::Gif, EngineType::VexanaLive, EngineType::WebViewLive);
        assert!(customizable(WallpaperType::Gif, &built_in, Some(&report)));
    }

    #[test]
    fn the_engine_choices_follow_the_settings_the_service_applies() {
        let mut chosen = choices();
        chosen.apply(&SettingChange::GifEngine(EngineType::VexanaLive));
        assert!(!customizable(WallpaperType::Gif, &chosen, None));
        chosen.apply(&SettingChange::GifEngine(EngineType::WebViewLive));
        assert!(customizable(WallpaperType::Gif, &chosen, None));
        let before = chosen;
        chosen.apply(&SettingChange::WallpaperLoop(false));
        assert_eq!(chosen, before, "a setting that is no engine changes nothing");
    }

    #[test]
    fn a_compatible_video_theme_can_be_used() {
        let idle = runtime(None, false, RuleState::None);
        assert_eq!(state(&video(), &idle, true), CardUse::Enabled);
        assert_eq!(
            use_state(&video(), None, Some(&ready()), true),
            CardUse::Enabled,
            "no runtime report yet is not a reason"
        );
    }

    #[test]
    fn a_web_theme_can_be_used_when_the_service_reports_web_as_playable() {
        let idle = runtime(None, false, RuleState::None);
        let web = theme(WallpaperType::Web, Compatibility::Compatible);
        assert_eq!(state(&web, &idle, true), CardUse::Enabled);
    }

    #[test]
    fn a_supported_type_no_installed_engine_plays_has_its_own_reason() {
        let idle = runtime(None, false, RuleState::None);
        let web = theme(WallpaperType::Web, Compatibility::Compatible);
        let no_cef = EngineReportView {
            playable: vec![WallpaperType::Video],
            ..ready()
        };
        assert_eq!(
            use_state(&web, Some(&idle), Some(&no_cef), true),
            CardUse::Disabled(DisabledReason::NoEngine)
        );
        assert_eq!(
            use_state(&video(), Some(&idle), Some(&no_cef), true),
            CardUse::Enabled,
            "the type that plays is not affected"
        );
    }

    #[test]
    fn gif_url_and_youtube_themes_are_usable_once_the_service_reports_them_and_application_themes_are_not() {
        let idle = runtime(None, false, RuleState::None);
        let round_b = EngineReportView {
            supported: vec![
                WallpaperType::Gif,
                WallpaperType::Video,
                WallpaperType::Url,
                WallpaperType::Web,
                WallpaperType::YouTube,
            ],
            playable: vec![
                WallpaperType::Gif,
                WallpaperType::Video,
                WallpaperType::Url,
                WallpaperType::Web,
                WallpaperType::YouTube,
            ],
            ..ready()
        };
        for kind in [WallpaperType::Gif, WallpaperType::Url, WallpaperType::YouTube] {
            assert_eq!(
                use_state(
                    &theme(kind, Compatibility::Compatible),
                    Some(&idle),
                    Some(&round_b),
                    true
                ),
                CardUse::Enabled,
                "{kind:?}"
            );
        }
        assert_eq!(
            use_state(
                &theme(WallpaperType::Application, Compatibility::Compatible),
                Some(&idle),
                Some(&round_b),
                true
            ),
            CardUse::Disabled(DisabledReason::UnsupportedType),
            "Application waits for Round E"
        );
    }

    #[test]
    fn the_card_waits_for_the_engine_report_before_it_allows_use() {
        let idle = runtime(None, false, RuleState::None);
        assert_eq!(
            use_state(&video(), Some(&idle), None, true),
            CardUse::Disabled(DisabledReason::Unavailable)
        );
    }

    #[test]
    fn the_engine_reasons_come_after_the_newer_theme_and_before_the_selection_and_the_rule() {
        let paused = runtime(Some("Rain"), true, RuleState::Paused);
        let none = EngineReportView {
            playable: Vec::new(),
            ..ready()
        };
        let web = theme(WallpaperType::Web, Compatibility::Compatible);
        assert_eq!(
            use_state(&newer(WallpaperType::Web), Some(&paused), Some(&none), true),
            CardUse::Disabled(DisabledReason::NewerVersion)
        );
        assert_eq!(
            use_state(&web, Some(&paused), Some(&none), true),
            CardUse::Disabled(DisabledReason::NoEngine)
        );
    }

    #[test]
    fn no_connection_wins_over_every_other_reason() {
        let paused = runtime(Some("Rain"), true, RuleState::Paused);
        let reason = CardUse::Disabled(DisabledReason::Unavailable);
        assert_eq!(state(&newer(WallpaperType::Web), &paused, false), reason);
        assert_eq!(state(&video(), &paused, false), reason);
    }

    #[test]
    fn a_newer_theme_is_refused_before_its_type_is_looked_at() {
        let idle = runtime(None, false, RuleState::None);
        assert_eq!(
            state(&newer(WallpaperType::Web), &idle, true),
            CardUse::Disabled(DisabledReason::NewerVersion)
        );
    }

    #[test]
    fn a_type_the_service_does_not_report_as_supported_is_not_supported_yet() {
        let idle = runtime(None, false, RuleState::None);
        for kind in [
            WallpaperType::Gif,
            WallpaperType::Url,
            WallpaperType::YouTube,
            WallpaperType::Application,
        ] {
            assert_eq!(
                state(&theme(kind, Compatibility::Compatible), &idle, true),
                CardUse::Disabled(DisabledReason::UnsupportedType),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn a_type_that_is_not_supported_beats_the_rule_and_the_selection() {
        let paused = runtime(Some("Rain"), true, RuleState::Paused);
        assert_eq!(
            state(&theme(WallpaperType::Gif, Compatibility::Compatible), &paused, true),
            CardUse::Disabled(DisabledReason::UnsupportedType)
        );
    }

    #[test]
    fn the_theme_that_plays_is_selected_and_one_that_does_not_run_can_be_used_again() {
        let playing = runtime(Some("Rain"), true, RuleState::None);
        assert_eq!(
            state(&video(), &playing, true),
            CardUse::Disabled(DisabledReason::Selected)
        );
        let stopped = runtime(Some("Rain"), false, RuleState::None);
        assert_eq!(state(&video(), &stopped, true), CardUse::Enabled);
        let other = runtime(Some("Snow"), true, RuleState::None);
        assert_eq!(state(&video(), &other, true), CardUse::Enabled);
    }

    #[test]
    fn a_fullscreen_rule_disables_use_until_it_lifts() {
        let paused = runtime(Some("Snow"), true, RuleState::Paused);
        assert_eq!(
            state(&video(), &paused, true),
            CardUse::Disabled(DisabledReason::Paused(None))
        );
        let closed = runtime(None, false, RuleState::Closed);
        assert_eq!(
            state(&video(), &closed, true),
            CardUse::Disabled(DisabledReason::Closed(None))
        );
        let selected = runtime(Some("Rain"), true, RuleState::Paused);
        assert_eq!(
            state(&video(), &selected, true),
            CardUse::Disabled(DisabledReason::Selected),
            "selected and running comes before the rule"
        );
    }

    #[test]
    fn a_card_a_rule_disables_names_the_condition_the_service_reports() {
        let mut paused = runtime(Some("Snow"), true, RuleState::Paused);
        paused.rule_condition = Some(RuleCondition::Processor);
        let CardUse::Disabled(reason) = state(&video(), &paused, true) else {
            panic!("a paused wallpaper disables Use");
        };
        assert_eq!(reason, DisabledReason::Paused(Some(RuleCondition::Processor)));
        assert_eq!(&*reason.tooltip(), "Use (Paused): Processor Usage");

        let mut closed = runtime(None, false, RuleState::Closed);
        closed.rule_condition = Some(RuleCondition::Lock);
        let CardUse::Disabled(reason) = state(&video(), &closed, true) else {
            panic!("a closed wallpaper disables Use");
        };
        assert_eq!(&*reason.tooltip(), "Use (Closed): Session Lock");
    }

    #[test]
    fn every_condition_reads_the_same_in_the_use_tooltip_as_in_the_tray() {
        for condition in RuleCondition::ORDER {
            let tooltip = DisabledReason::Paused(Some(condition)).tooltip();
            assert!(
                tooltip.ends_with(&format!(": {}", condition.title())),
                "{tooltip} does not end with the tray's {}",
                condition.title()
            );
        }
    }

    #[test]
    fn a_card_without_an_active_rule_has_no_suffix_and_stays_enabled() {
        let mut none = runtime(None, false, RuleState::None);
        none.rule_condition = Some(RuleCondition::Memory);
        assert_eq!(state(&video(), &none, true), CardUse::Enabled);
    }

    #[test]
    fn card_preview_hides_the_strip_only_while_it_plays_and_hide_is_on() {
        assert!(strip_visible(false, false));
        assert!(strip_visible(false, true), "no preview, the strip stays");
        assert!(strip_visible(true, false), "hide is off, the strip stays");
        assert!(!strip_visible(true, true));
    }

    #[test]
    fn the_tooltips_are_the_english_texts_of_the_ui_spec() {
        assert_eq!(&*DisabledReason::Unavailable.tooltip(), "Use (Unavailable)");
        assert_eq!(
            &*DisabledReason::NewerVersion.tooltip(),
            "Update Sucrose to use this theme"
        );
        assert_eq!(
            &*DisabledReason::UnsupportedType.tooltip(),
            "This wallpaper type is not supported yet."
        );
        assert_eq!(
            &*DisabledReason::NoEngine.tooltip(),
            "No installed engine can play this wallpaper. Check Wallpaper settings."
        );
        assert_eq!(&*DisabledReason::Selected.tooltip(), "Use (Selected)");
        assert_eq!(&*DisabledReason::Paused(None).tooltip(), "Use (Paused)");
        assert_eq!(&*DisabledReason::Closed(None).tooltip(), "Use (Closed)");
        assert_eq!(
            &*DisabledReason::Moving.tooltip(),
            "Please wait while the location is being changed"
        );
    }

    #[test]
    fn rtl_the_tooltip_of_a_disabled_card_is_one_right_to_left_sentence() {
        // Embeddings (docs/GPUI.md limit 2): right-to-left, and the pop. Every part here is an Arabic or Hebrew text, so
        // the parts of the PausedBy sentence, embedded by their first letter, are right-to-left runs too.
        const RLE: char = '\u{202B}';
        const PDF: char = '\u{202C}';
        for locale in ["ar", "he"] {
            test_log::set_locale(locale);
            let plain = |key: &str| rust_i18n::t!(key, locale = locale).into_owned();
            let use_text = plain("Portal.LibraryCard.MenuUse");
            assert_ne!(use_text, "Use", "{locale} has its own text for Use");
            // "Use (<state>)" is put together from two texts: each is a run of its own, and the line around them is one
            // right-to-left run, so "Use" stands at the right and the state in its parentheses left of it.
            for (reason, state_key) in [
                (DisabledReason::Selected, "Portal.LibraryCard.Selected"),
                (DisabledReason::Paused(None), "Portal.LibraryCard.Paused"),
                (DisabledReason::Closed(None), "Portal.LibraryCard.Closed"),
            ] {
                let state = plain(state_key);
                assert_eq!(
                    reason.tooltip().as_ref(),
                    format!("{RLE}{RLE}{use_text}{PDF} ({RLE}{state}{PDF}){PDF}"),
                    "{locale}: {reason:?}"
                );
            }
            // With the condition a rule names, the sentence comes from a key that has no word of its own: it is one
            // right-to-left run as well, with each part a run of its own in it.
            let condition = RuleCondition::Memory;
            let filled = plain("Portal.LibraryCard.PausedBy")
                .replace("%{use}", &format!("{RLE}{use_text}{PDF}"))
                .replace("%{state}", &format!("{RLE}{}{PDF}", plain("Portal.LibraryCard.Paused")))
                .replace("%{condition}", &format!("{RLE}{}{PDF}", plain(rule_keys(condition).0)));
            assert_eq!(
                DisabledReason::Paused(Some(condition)).tooltip().as_ref(),
                format!("{RLE}{filled}{PDF}"),
                "{locale}"
            );
        }
        test_log::set_locale("en");
    }

    #[test]
    fn the_selected_pill_follows_the_theme_on_the_target_monitor() {
        // The service reports the theme of the target monitor as selected (RuntimeState.selected): the card of that
        // theme says Selected, the card of a theme that plays only on another monitor can be used there.
        let on_target = runtime(Some("Rain"), true, RuleState::None);
        assert_eq!(
            state(&video(), &on_target, true),
            CardUse::Disabled(DisabledReason::Selected)
        );
        let mut elsewhere = video();
        "Snow".clone_into(&mut elsewhere.folder);
        assert_eq!(
            state(&elsewhere, &on_target, true),
            CardUse::Enabled,
            "Use goes to the target monitor, where this theme does not play"
        );
        let nothing_on_target = runtime(None, true, RuleState::None);
        assert_eq!(state(&video(), &nothing_on_target, true), CardUse::Enabled);
    }

    #[test]
    fn a_library_move_disables_use_before_any_other_reason_but_the_connection() {
        let moving = RuntimeState {
            library_moving: true,
            ..runtime(Some("Rain"), true, RuleState::Paused)
        };
        let reason = CardUse::Disabled(DisabledReason::Moving);
        assert_eq!(state(&video(), &moving, true), reason);
        assert_eq!(state(&newer(WallpaperType::Web), &moving, true), reason);
        assert_eq!(
            state(&video(), &moving, false),
            CardUse::Disabled(DisabledReason::Unavailable)
        );
    }

    fn display(number: u8, theme: Option<&str>, running: bool, connected: bool) -> DisplayView {
        DisplayView {
            monitor_id: format!("monitor-{number}"),
            device_name: format!("\\\\.\\DISPLAY{number}"),
            number,
            rect: [0, 0, 1920, 1080],
            primary: number == 1,
            connected,
            theme: theme.map(str::to_owned),
            running,
            engine: None,
        }
    }

    fn badges(displays: &[DisplayView], mode: DisplayScreenType) -> Vec<Badge> {
        monitor_badges("Rain", displays, mode)
    }

    #[test]
    fn badges_a_theme_on_two_monitors_has_one_badge_per_monitor() {
        let displays = [
            display(1, Some("Rain"), true, true),
            display(9, Some("Rain"), true, true),
        ];
        assert_eq!(
            badges(&displays, DisplayScreenType::PerDisplay),
            [Badge::Monitor(1), Badge::Monitor(9)]
        );
    }

    #[test]
    fn badges_a_theme_on_one_monitor_has_one_badge_and_the_other_monitor_none() {
        let displays = [
            display(1, Some("Rain"), true, true),
            display(9, Some("Snow"), true, true),
        ];
        assert_eq!(badges(&displays, DisplayScreenType::PerDisplay), [Badge::Monitor(1)]);
        assert_eq!(
            monitor_badges("Snow", &displays, DisplayScreenType::PerDisplay),
            [Badge::Monitor(9)]
        );
    }

    #[test]
    fn badges_the_third_and_later_monitors_collapse_into_more() {
        let three = [
            display(1, Some("Rain"), true, true),
            display(2, Some("Rain"), true, true),
            display(9, Some("Rain"), true, true),
        ];
        assert_eq!(
            badges(&three, DisplayScreenType::PerDisplay),
            [Badge::Monitor(1), Badge::Monitor(2), Badge::More(vec![9])]
        );
        let five: Vec<DisplayView> = [1, 2, 3, 4, 9]
            .into_iter()
            .map(|number| display(number, Some("Rain"), true, true))
            .collect();
        assert_eq!(
            badges(&five, DisplayScreenType::PerDisplay),
            [Badge::Monitor(1), Badge::Monitor(2), Badge::More(vec![3, 4, 9])]
        );
    }

    #[test]
    fn badges_span_and_duplicate_show_one_all_badge_however_many_monitors_play() {
        let displays = [
            display(1, Some("Rain"), true, true),
            display(9, Some("Rain"), true, true),
        ];
        for mode in [DisplayScreenType::SpanAcross, DisplayScreenType::SameDuplicate] {
            assert_eq!(badges(&displays, mode), [Badge::All], "{mode:?}");
        }
        let one = [display(1, Some("Rain"), true, true)];
        assert_eq!(badges(&one, DisplayScreenType::SameDuplicate), [Badge::All]);
    }

    #[test]
    fn badges_a_theme_that_does_not_run_has_none() {
        let assigned_only = [display(1, Some("Rain"), false, true)];
        assert!(badges(&assigned_only, DisplayScreenType::PerDisplay).is_empty());
        assert!(badges(&assigned_only, DisplayScreenType::SameDuplicate).is_empty());
        let other = [display(1, Some("Snow"), true, true)];
        assert!(badges(&other, DisplayScreenType::PerDisplay).is_empty());
        assert!(badges(&[], DisplayScreenType::SpanAcross).is_empty());
        let empty = [display(1, None, false, true)];
        assert!(badges(&empty, DisplayScreenType::PerDisplay).is_empty());
    }

    #[test]
    fn badges_a_monitor_that_is_not_connected_never_gives_one() {
        let displays = [
            display(1, Some("Rain"), true, true),
            display(9, Some("Rain"), true, false),
        ];
        assert_eq!(badges(&displays, DisplayScreenType::PerDisplay), [Badge::Monitor(1)]);
        let gone = [display(9, Some("Rain"), true, false)];
        assert!(badges(&gone, DisplayScreenType::PerDisplay).is_empty());
        assert!(badges(&gone, DisplayScreenType::SameDuplicate).is_empty());
    }

    #[test]
    fn badges_say_where_in_the_words_of_the_ui_spec() {
        assert_eq!(&*Badge::Monitor(1).text(), "1");
        assert_eq!(&*Badge::Monitor(1).description(), "Playing on monitor 1");
        assert_eq!(&*Badge::All.text(), "All");
        assert_eq!(&*Badge::All.description(), "Playing on all monitors");
        assert_eq!(&*Badge::More(vec![9]).text(), "+1");
        assert_eq!(&*Badge::More(vec![9]).description(), "Also playing on monitor 9");
        assert_eq!(&*Badge::More(vec![3, 4, 9]).text(), "+3");
        assert_eq!(
            &*Badge::More(vec![3, 4, 9]).description(),
            "Also playing on monitors 3, 4, 9"
        );
    }

    /// A window root that shows one card with `badges` (and the Selected pill when `selected`); a click counts as Use.
    struct BadgeHost {
        badges: Vec<Badge>,
        selected: bool,
        used: Rc<Cell<usize>>,
        focus: FocusHandle,
    }

    impl Render for BadgeHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let used = self.used.clone();
            let data = CardData {
                index: 0,
                title: "Rain".into(),
                description: None,
                thumb: Thumb::Failed,
                needs_newer_app: false,
                selected: self.selected,
                badges: self.badges.clone(),
                pending: false,
                state: CardUse::Enabled,
                focus: self.focus.clone(),
                on_use: Rc::new(move |_, _| used.set(used.get() + 1)),
                on_arrow: Rc::new(|_, _, _| {}),
                preview: None,
                preview_hide: false,
                on_hover: Rc::new(|_, _, _| {}),
                customize: None,
                menu: None,
            };
            render_card(data, px(240.), cx)
        }
    }

    /// A window root that shows one card with a Customize icon; Use and Customize are counted apart.
    struct CustomizeHost {
        used: Rc<Cell<usize>>,
        customized: Rc<Cell<usize>>,
        needs_newer_app: bool,
        focus: FocusHandle,
    }

    impl Render for CustomizeHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let used = self.used.clone();
            let customized = self.customized.clone();
            let data = CardData {
                index: 0,
                title: "Rain".into(),
                description: None,
                thumb: Thumb::Failed,
                needs_newer_app: self.needs_newer_app,
                selected: false,
                badges: Vec::new(),
                pending: false,
                state: CardUse::Enabled,
                focus: self.focus.clone(),
                on_use: Rc::new(move |_, _| used.set(used.get() + 1)),
                on_arrow: Rc::new(|_, _, _| {}),
                preview: None,
                preview_hide: false,
                on_hover: Rc::new(|_, _, _| {}),
                customize: Some(Rc::new(move |_, _| customized.set(customized.get() + 1))),
                menu: None,
            };
            render_card(data, px(240.), cx)
        }
    }

    /// A window root that shows one card with every overlay: the Selected pill, a monitor badge, the incompatible pill and
    /// the Customize icon.
    struct OverlayHost {
        focus: FocusHandle,
    }

    impl Render for OverlayHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let data = CardData {
                index: 0,
                title: "Rain".into(),
                description: None,
                thumb: Thumb::Failed,
                needs_newer_app: true,
                selected: true,
                badges: vec![Badge::Monitor(1)],
                pending: false,
                state: CardUse::Enabled,
                focus: self.focus.clone(),
                on_use: Rc::new(|_, _| {}),
                on_arrow: Rc::new(|_, _, _| {}),
                preview: None,
                preview_hide: false,
                on_hover: Rc::new(|_, _, _| {}),
                customize: Some(Rc::new(|_, _| {})),
                menu: None,
            };
            render_card(data, px(240.), cx)
        }
    }

    /// The bounds of the overlays of a 240 px card drawn in the language of `code`: the pills row, the Selected pill, the
    /// badge, the incompatible pill and the Customize icon.
    fn overlays(code: &str, cx: &mut TestAppContext) -> [Bounds<Pixels>; 5] {
        use crate::i18n;
        use sucrose_core::language::{Language, Source};

        cx.update(gpui_kit::init);
        cx.update(|cx| {
            let language = Language::from_code(code).expect("one of the 25 languages");
            i18n::apply_language(language, Source::Settings, cx);
        });
        let (_, window) = cx.add_window_view(|_, cx| OverlayHost {
            focus: cx.focus_handle(),
        });
        window.run_until_parked();
        let mut bounds = |name: &'static str| {
            window
                .debug_bounds(name)
                .unwrap_or_else(|| panic!("the card has {name}"))
        };
        [
            bounds("card-pills"),
            bounds("card-selected"),
            bounds("card-badge"),
            bounds("card-newer"),
            bounds("card-customize"),
        ]
    }

    fn near(value: Pixels, expected: f32) -> bool {
        (f32::from(value) - expected).abs() < 0.5
    }

    #[gpui_kit::test]
    fn rtl_card_overlays_swap_corners(cx: &mut TestAppContext) {
        // UI-SPEC Library card: the Selected pill and the badges at the start corner; at the end corner, from the end inward,
        // the More button (8 px inside the 1 px border, 32 px), Customize (32 px) and the incompatible pill, which this card
        // has next to Customize at 72 px from the edge (a real card has no Customize icon while it has the pill).
        let [pills, selected, badge, newer, customize] = overlays("EN", cx);
        assert!(
            near(pills.left(), 9.),
            "English: the pills start at the left: {pills:?}"
        );
        assert!(
            near(newer.right(), 167.),
            "English: the incompatible pill is at the right, inside Customize: {newer:?}"
        );
        assert!(
            near(customize.right(), 199.),
            "English: Customize is left of More, which has the corner: {customize:?}"
        );
        assert!(
            selected.right() <= badge.left(),
            "English: Selected, then the badge: {selected:?} {badge:?}"
        );

        for code in ["AR", "HE"] {
            let [pills, selected, badge, newer, customize] = overlays(code, cx);
            assert!(
                near(pills.right(), 231.),
                "{code}: the pills start at the right: {pills:?}"
            );
            assert!(
                near(newer.left(), 73.),
                "{code}: the incompatible pill is at the left, inside Customize: {newer:?}"
            );
            assert!(
                near(customize.left(), 41.),
                "{code}: Customize is right of More, which has the corner: {customize:?}"
            );
            assert!(
                badge.right() <= selected.left(),
                "{code}: Selected on the right, the badge next to it: {selected:?} {badge:?}"
            );
        }
    }

    #[gpui_kit::test]
    fn a_click_on_the_customize_icon_customizes_and_never_starts_use(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let used = Rc::new(Cell::new(0));
        let customized = Rc::new(Cell::new(0));
        let (used_shared, customized_shared) = (used.clone(), customized.clone());
        let (_, window) = cx.add_window_view(|_, cx| CustomizeHost {
            used: used_shared,
            customized: customized_shared,
            needs_newer_app: false,
            focus: cx.focus_handle(),
        });
        window.run_until_parked();

        // The 32 px hit area sits 8 px from the top and 40 px (the More button's 32 px and the inset) from the right edge of
        // the 240 px card: its centre is (183, 24).
        window.simulate_click(point(px(183.), px(24.)), Modifiers::default());
        window.run_until_parked();

        assert_eq!(customized.get(), 1, "the icon got the click");
        assert_eq!(used.get(), 0, "the card did not");
        // A click elsewhere on the card is still Use.
        window.simulate_click(point(px(100.), px(100.)), Modifiers::default());
        window.run_until_parked();
        assert_eq!(used.get(), 1);
        assert_eq!(customized.get(), 1);
    }

    #[gpui_kit::test]
    fn the_customize_icon_moves_left_of_the_newer_version_pill(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let used = Rc::new(Cell::new(0));
        let customized = Rc::new(Cell::new(0));
        let (used_shared, customized_shared) = (used.clone(), customized.clone());
        let (_, window) = cx.add_window_view(|_, cx| CustomizeHost {
            used: used_shared,
            customized: customized_shared,
            needs_newer_app: true,
            focus: cx.focus_handle(),
        });
        window.run_until_parked();

        // The pill sits inside Customize, so the icon keeps its place: (183, 24).
        window.simulate_click(point(px(183.), px(24.)), Modifiers::default());
        window.run_until_parked();

        assert_eq!((customized.get(), used.get()), (1, 0));
    }

    #[gpui_kit::test]
    fn a_click_on_a_badge_is_a_click_on_the_card_and_nothing_else(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let used = Rc::new(Cell::new(0));
        let shared = used.clone();
        let (_, window) = cx.add_window_view(|_, cx| BadgeHost {
            badges: vec![Badge::Monitor(1), Badge::Monitor(9), Badge::More(vec![3, 4])],
            selected: true,
            used: shared,
            focus: cx.focus_handle(),
        });
        window.run_until_parked();
        // The Selected pill is about 90 px wide at the card's top-left corner: 8 px inset, 8 px gap, then the badges.
        window.simulate_click(point(px(130.), px(18.)), Modifiers::default());
        window.run_until_parked();
        assert_eq!(used.get(), 1, "the card got the click");
    }

    #[gpui_kit::test]
    fn badges_render_without_the_selected_pill_and_with_it(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        for selected in [false, true] {
            for badges in [vec![], vec![Badge::All], vec![Badge::Monitor(1), Badge::Monitor(9)]] {
                let (_, window) = cx.add_window_view(|_, cx| BadgeHost {
                    badges,
                    selected,
                    used: Rc::new(Cell::new(0)),
                    focus: cx.focus_handle(),
                });
                window.run_until_parked();
            }
        }
    }

    /// A two-frame image whose frames last 20 ms each.
    fn two_frames() -> Arc<RenderImage> {
        let frame = || {
            Frame::from_parts(
                RgbaImage::from_pixel(4, 4, Rgba([1, 2, 3, 255])),
                0,
                0,
                Delay::from_numer_denom_ms(20, 1),
            )
        };
        Arc::new(RenderImage::new(vec![frame(), frame()]))
    }

    /// A window root that shows one card whose preview is `preview`, with handlers that do nothing.
    struct PreviewHost {
        preview: Arc<RenderImage>,
        focus: FocusHandle,
    }

    impl Render for PreviewHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let data = CardData {
                index: 0,
                title: "Rain".into(),
                description: None,
                thumb: Thumb::Failed,
                needs_newer_app: false,
                selected: false,
                badges: Vec::new(),
                pending: false,
                state: CardUse::Enabled,
                focus: self.focus.clone(),
                on_use: Rc::new(|_, _| {}),
                on_arrow: Rc::new(|_, _, _| {}),
                preview: Some(self.preview.clone()),
                preview_hide: true,
                on_hover: Rc::new(|_, _, _| {}),
                customize: None,
                menu: None,
            };
            render_card(data, px(240.), cx)
        }
    }

    /// A window root that shows `preview` as a bare `img()` without an element id.
    struct BareHost {
        preview: Arc<RenderImage>,
    }

    impl Render for BareHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            img(ImageSource::Render(self.preview.clone())).size_full()
        }
    }

    /// Activates `window`, redraws it twice with a real pause longer than a frame between the draws, and says whether
    /// every frame of `image` was painted (GPUI times the frames with the real clock).
    fn paints_every_frame(window: &mut VisualTestContext, image: &Arc<RenderImage>) -> bool {
        window.update(|window, _| window.activate_window());
        window.run_until_parked();
        window.update(|window, _| assert!(window.is_window_active(), "the test window is active"));
        for round in 0..2 {
            window.update(|window, _| window.refresh());
            window.run_until_parked();
            if round == 0 {
                std::thread::sleep(Duration::from_millis(60));
            }
        }
        window.update(|window, _| window.has_image_atlas_entry(image))
    }

    #[gpui_kit::test]
    fn card_preview_paints_its_second_frame(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let image = two_frames();
        let shown = image.clone();
        let (_, window) = cx.add_window_view(|_, cx| PreviewHost {
            preview: shown,
            focus: cx.focus_handle(),
        });
        assert!(
            paints_every_frame(window, &image),
            "the card's preview advanced to frame 1"
        );
    }

    #[gpui_kit::test]
    fn card_preview_without_an_id_stays_on_frame_zero(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let image = two_frames();
        let shown = image.clone();
        let (_, window) = cx.add_window_view(|_, _| BareHost { preview: shown });
        assert!(
            !paints_every_frame(window, &image),
            "an img() without an element id keeps no frame state, so it never leaves frame 0"
        );
    }

    /// A box of 270 px with the strip of a store card in it.
    struct StripHost {
        title: gpui_kit::SharedString,
        description: gpui_kit::SharedString,
    }

    impl Render for StripHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            use gpui_kit::{ParentElement as _, div};
            div().relative().w(px(270.)).h(px(120.)).child(super::title_strip(
                &self.title,
                Some(&self.description),
                super::Strip::Store(0),
            ))
        }
    }

    /// A window root that shows one 240 px library card with a title, a description and, when `disabled`, the reason Selected.
    struct TipHost {
        description: Option<gpui_kit::SharedString>,
        disabled: bool,
        focus: FocusHandle,
    }

    impl Render for TipHost {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let data = CardData {
                index: 0,
                title: "Rain".into(),
                description: self.description.clone(),
                thumb: Thumb::Failed,
                needs_newer_app: false,
                selected: false,
                badges: Vec::new(),
                pending: false,
                state: if self.disabled {
                    CardUse::Disabled(DisabledReason::Selected)
                } else {
                    CardUse::Enabled
                },
                focus: self.focus.clone(),
                on_use: Rc::new(|_, _| {}),
                on_arrow: Rc::new(|_, _, _| {}),
                preview: None,
                preview_hide: false,
                on_hover: Rc::new(|_, _, _| {}),
                customize: None,
                menu: None,
            };
            render_card(data, px(240.), cx)
        }
    }

    /// Rests the pointer at `at` and returns the tooltip texts and alignments the helpers built.
    fn rest_at(window: &mut VisualTestContext, at: gpui_kit::Point<Pixels>) -> (Vec<String>, Vec<String>) {
        test_log::start();
        window.simulate_mouse_move(at, None, Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        let log = test_log::take();
        let of = |key: &str| -> Vec<String> {
            log.iter()
                .filter(|(logged, _)| logged == key)
                .map(|(_, text)| text.clone())
                .collect()
        };
        (of("tooltip"), of("tooltip-align"))
    }

    /// A tip host drawn once: the window the tests rest the pointer in.
    fn tip_window<'a>(
        description: Option<&str>,
        disabled: bool,
        cx: &'a mut TestAppContext,
    ) -> &'a mut VisualTestContext {
        let description = description.map(gpui_kit::SharedString::from);
        let (_, window) = cx.add_window_view(|_, cx| TipHost {
            description,
            disabled,
            focus: cx.focus_handle(),
        });
        window.run_until_parked();
        window.update(|window, cx| _ = window.draw(cx));
        window
    }

    #[gpui_kit::test]
    fn library_card_title_and_description_have_tooltips_like_the_legacy_card(cx: &mut TestAppContext) {
        const ARABIC: &str =
            "\u{0645}\u{0631}\u{062D}\u{0628}\u{0627} \u{0628}\u{0627}\u{0644}\u{0639}\u{0627}\u{0644}\u{0645}.";
        cx.update(gpui_kit::init);
        // (language of the Portal, description, the edge its tooltip is aligned to, the embedding it starts with)
        for (code, description, align, embedding) in [
            ("tr", ARABIC, "right", '\u{202B}'),
            ("ar", ARABIC, "right", '\u{202B}'),
            ("ar", "Rain on the window.", "left", '\u{202A}'),
            ("en", "Rain on the window.", "left", '\u{202A}'),
        ] {
            test_log::set_locale(code);
            let window = tip_window(Some(description), false, cx);
            let at = |window: &mut VisualTestContext, selector: &'static str| {
                window
                    .debug_bounds(selector)
                    .unwrap_or_else(|| panic!("{code}: the card has {selector}"))
                    .center()
            };
            let title_at = at(window, "card-strip-title");
            let (texts, aligns) = rest_at(window, title_at);
            assert_eq!(
                texts,
                vec!["\u{202A}Rain\u{202C}".to_owned()],
                "{code}: the title tooltip"
            );
            assert_eq!(aligns, vec!["left".to_owned()], "{code}: the title tooltip");
            let description_at = at(window, "card-strip-description");
            let (texts, aligns) = rest_at(window, description_at);
            assert_eq!(
                texts,
                vec![format!("{embedding}{description}\u{202C}")],
                "{code}: the description tooltip is the text the line draws"
            );
            assert_eq!(aligns, vec![align.to_owned()], "{code}: the description tooltip");
        }
        // A card without a description has no description line and so no tooltip for it.
        test_log::set_locale("en");
        let window = tip_window(None, false, cx);
        assert!(window.debug_bounds("card-strip-description").is_none());
        let title_at = window
            .debug_bounds("card-strip-title")
            .expect("the title line")
            .center();
        let (texts, _) = rest_at(window, title_at);
        assert_eq!(texts, vec!["\u{202A}Rain\u{202C}".to_owned()]);
    }

    #[gpui_kit::test]
    fn library_card_a_disabled_card_shows_its_reason_off_the_title_lines(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        test_log::set_locale("en");
        let window = tip_window(Some("Rain on the window."), true, cx);
        let reason = DisabledReason::Selected.tooltip().to_string();
        // The cover, away from the strip at the bottom.
        let (texts, aligns) = rest_at(window, point(px(120.), px(20.)));
        assert_eq!(texts, vec![reason], "the cover shows the reason, never the title");
        assert_eq!(aligns, vec!["left".to_owned()]);
        // The title line: the innermost tooltip of the frame is the line's own.
        let title_at = window
            .debug_bounds("card-strip-title")
            .expect("the title line")
            .center();
        let (texts, _) = rest_at(window, title_at);
        assert_eq!(texts.last(), Some(&"\u{202A}Rain\u{202C}".to_owned()));
    }

    #[gpui_kit::test]
    fn store_card_tooltips_carry_the_drawn_text_aligned_by_its_own_direction(cx: &mut TestAppContext) {
        const ARABIC: &str =
            "\u{0645}\u{0631}\u{062D}\u{0628}\u{0627} \u{0628}\u{0627}\u{0644}\u{0639}\u{0627}\u{0644}\u{0645}.";
        cx.update(gpui_kit::init);
        // (language of the Portal, description, the edge its tooltip is aligned to, the embedding it starts with)
        for (code, description, align, embedding) in [
            ("tr", ARABIC, "right", '\u{202B}'),
            ("ar", "Rain on the window.", "left", '\u{202A}'),
            ("en", "Rain on the window.", "left", '\u{202A}'),
        ] {
            test_log::set_locale(code);
            let (_, window) = cx.add_window_view(|_, _| StripHost {
                title: "Rain".into(),
                description: description.into(),
            });
            window.run_until_parked();
            window.update(|window, cx| _ = window.draw(cx));
            let rest_on = |selector: &'static str, window: &mut VisualTestContext| {
                let at = window
                    .debug_bounds(selector)
                    .unwrap_or_else(|| panic!("{code}: the strip has {selector}"))
                    .center();
                test_log::start();
                window.simulate_mouse_move(at, None, Modifiers::none());
                window.executor().advance_clock(Duration::from_secs(1));
                window.run_until_parked();
                let log = test_log::take();
                let of = |key: &str| -> Vec<String> {
                    log.iter()
                        .filter(|(logged, _)| logged == key)
                        .map(|(_, text)| text.clone())
                        .collect()
                };
                (of("tooltip"), of("tooltip-align"))
            };
            let (texts, aligns) = rest_on("card-strip-title", window);
            assert_eq!(
                texts,
                vec!["\u{202A}Rain\u{202C}".to_owned()],
                "{code}: the title tooltip"
            );
            assert_eq!(aligns, vec!["left".to_owned()], "{code}: the title tooltip");
            let (texts, aligns) = rest_on("card-strip-description", window);
            assert_eq!(
                texts,
                vec![format!("{embedding}{description}\u{202C}")],
                "{code}: the description tooltip is the text the line draws"
            );
            assert_eq!(aligns, vec![align.to_owned()], "{code}: the description tooltip");
        }
        test_log::set_locale("en");
    }
}
