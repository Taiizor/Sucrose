//! One store card (UI-SPEC "Store page (Round B)", the Store card): the library card's anatomy without the Selected pill and the
//! monitor badges. The cover fills it, the strip at the bottom holds the title over the description, drawn in their own
//! direction. A card whose details the service could not load shows a 2 px ring in the destructive color and a
//! `TriangleAlert` glyph in the circle where the install control goes.
//!
//! The top end edge holds, from the end inward: the More button (hover or focus), then the install control or, on a theme that
//! needs a newer Sucrose, the red `PackageX` pill and no install control.
//!
//! The install control (STOR-04) is a circle: a `CloudDownload` on hover or focus while the card is idle (the whole card is
//! clickable and installs, with a hand cursor, as in legacy), a 28 px determinate ring around a `Download` glyph while it
//! installs, a `CloudCheck` in the success color or a `CloudOff` in the destructive color for 3 s after it ended.
//!
//! The card menu (Install Theme and Report Theme) opens on a right click at the pointer, from the More button below it and with
//! Shift+F10 or the Menu key while the card has the focus. Report Theme is enabled once the card's details are loaded. Install Theme is disabled while the card installs, while its details
//! are missing and, with its own suffix, while the theme needs a newer Sucrose.

use std::{rc::Rc, sync::Arc};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem, ShowContextMenu},
    progress::ProgressCircle,
    tooltip::Tooltip,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::{
    i18n::{tr, tr_with},
    library::{
        card::{HoverHandler, Strip, Thumb, cover_layer, strip_visible, title_strip},
        layout::CARD_HEIGHT,
    },
    theme::Mirror as _,
};

/// What a click on the card, on its install control or on the menu item Install Theme does.
pub type InstallHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// What the menu item Report Theme does: it opens the report dialog of the card.
pub type ReportHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Binds the Menu key to the context menu of the focused element, next to the Shift+F10 binding gpui-kit makes.
pub fn init(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("menu", ShowContextMenu, None)]);
}

/// The state of the menu item Install Theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuInstall {
    /// The theme can be installed now.
    Enabled,
    /// The card installs, or shows how its install ended, or its details are missing.
    Disabled,
    /// The theme needs a newer Sucrose than this one.
    Incompatible,
}

impl MenuInstall {
    /// The item's text: Install Theme, with the legacy-style suffix when the theme is incompatible.
    pub fn label(self) -> SharedString {
        match self {
            Self::Enabled | Self::Disabled => tr("Portal.StorePage.MenuInstall"),
            Self::Incompatible => tr("Portal.StorePage.MenuInstallIncompatible"),
        }
    }

    /// Whether choosing the item does anything.
    pub const fn enabled(self) -> bool {
        matches!(self, Self::Enabled)
    }

    /// The state for a card in `body` whose install control shows `control`.
    pub fn of(body: &Body, control: InstallControl, incompatible: bool) -> Self {
        match body {
            Body::Ready(_) if incompatible => Self::Incompatible,
            Body::Ready(_) if control == InstallControl::Idle => Self::Enabled,
            Body::Ready(_) | Body::Waiting | Body::DetailsMissing => Self::Disabled,
        }
    }
}

/// The card menu: Install Theme and Report Theme. The items are drawn as elements so the view tests can find them. Report Theme is
/// enabled once the card's details are loaded (`can_report`), whether or not the theme can be installed (a theme for a newer Sucrose
/// can still be reported, and a theme that installs can be reported while it installs).
fn card_menu(
    menu: PopupMenu,
    index: usize,
    state: MenuInstall,
    can_report: bool,
    on_install: &InstallHandler,
    on_report: &ReportHandler,
) -> PopupMenu {
    let label = state.label();
    let shown = label.clone();
    let on_install = Rc::clone(on_install);
    let report_label = tr("Portal.StorePage.MenuReport");
    let report_shown = report_label.clone();
    let on_report = Rc::clone(on_report);
    menu.item(
        PopupMenuItem::element(move |_, _| {
            div()
                .debug_selector(move || format!("store-menu-install-{index}"))
                .child(shown.clone())
        })
        .icon(IconName::CloudDownload)
        .accessibility_label(label)
        .disabled(!state.enabled())
        .on_click(move |_, window, cx| on_install(window, cx)),
    )
    .item(
        PopupMenuItem::element(move |_, _| {
            div()
                .debug_selector(move || format!("store-menu-report-{index}"))
                .child(report_shown.clone())
        })
        .icon(IconName::Flag)
        .accessibility_label(report_label)
        .disabled(!can_report)
        .on_click(move |_, window, cx| on_report(window, cx)),
    )
}

/// What the install control of a card shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallControl {
    /// Nothing is installing: the cloud button shows on hover or focus and a click installs.
    Idle,
    /// The theme is installing: the ring with its percent (0 to 99).
    Running {
        /// How far the download is.
        percent: u8,
    },
    /// The theme was added to the library (shown for 3 s).
    Added,
    /// The install failed (shown for 3 s).
    Failed,
}

/// What the card shows of a store theme whose details are known: its title and description from its cached
/// `SucroseInfo.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    /// The title as the strip shows it.
    pub title: SharedString,
    /// The description, when the theme has one.
    pub description: Option<SharedString>,
}

/// What a card is at this moment.
pub enum Body {
    /// The details are not there yet: the skeleton, no strip.
    Waiting,
    /// The service could not load them: the ring and the glyph.
    DetailsMissing,
    /// The details are known.
    Ready(Text),
}

/// Everything one store card needs to draw itself.
pub struct StoreCardData {
    /// The position on the page, for element ids.
    pub index: usize,
    /// What the card is.
    pub body: Body,
    /// The cover, in the states the library thumbnails have.
    pub thumb: Thumb,
    /// The animated preview that plays on this card, above the cover. It is painted with the element id
    /// `("store-card-preview", index)`: the id is what makes GPUI advance the frames of a multi-frame image (and, with reduced
    /// motion, keep the first frame).
    pub preview: Option<Arc<RenderImage>>,
    /// Whether the strip hides while the preview plays (`StorePreviewHide`).
    pub preview_hide: bool,
    /// What the pointer entering or leaving the card does (the hover preview).
    pub on_hover: HoverHandler,
    /// The state of the install control.
    pub install: InstallControl,
    /// What a click does: the page installs the theme unless it is already installing.
    pub on_install: InstallHandler,
    /// What the menu item Report Theme does: the page opens the report dialog of the card.
    pub on_report: ReportHandler,
    /// Whether the theme needs a newer Sucrose than this one (its cached `SucroseInfo.json` says so): the card shows the red
    /// pill, has no install control and cannot be installed.
    pub incompatible: bool,
    /// The card's keyboard focus: Shift+F10 and the Menu key open its menu while it holds the focus.
    pub focus: FocusHandle,
}

/// The card for `data`, `width` wide.
pub fn render_store_card(data: StoreCardData, width: Pixels, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let index = data.index;
    let missing = matches!(data.body, Body::DetailsMissing);
    let cover = match data.body {
        // Without details there is no cover to wait for: the static fill, and the ring says why.
        Body::DetailsMissing => Thumb::Idle,
        _ => data.thumb,
    };
    let strip = match &data.body {
        Body::Ready(text) if strip_visible(data.preview.is_some(), data.preview_hide) => Some(
            title_strip(&text.title, text.description.as_ref(), Strip::Store(index))
                .debug_selector(move || format!("store-card-strip-{index}")),
        ),
        Body::Ready(_) | Body::Waiting | Body::DetailsMissing => None,
    };
    let on_hover = data.on_hover;
    let on_install = data.on_install;
    // A theme for a newer Sucrose is told by its pill, has no install control and is not installed by a click.
    let incompatible = data.incompatible && matches!(data.body, Body::Ready(_));
    let menu_state = MenuInstall::of(&data.body, data.install, incompatible);
    // Report Theme is enabled once the card's details are loaded: its report carries the theme's versions.
    let can_report = matches!(data.body, Body::Ready(_));
    // A card whose details are still on their way has no menu yet.
    let has_menu = !matches!(data.body, Body::Waiting);
    let install = match &data.body {
        Body::Ready(text) if !incompatible => Some(render_install(index, data.install, &text.title, cx)),
        Body::Ready(_) | Body::Waiting | Body::DetailsMissing => None,
    };
    let clickable = matches!(data.body, Body::Ready(_)) && !incompatible;
    let idle = clickable && data.install == InstallControl::Idle;
    let label = match &data.body {
        Body::Ready(text) => Some(text.title.clone()),
        Body::Waiting | Body::DetailsMissing => None,
    };
    let reason = missing.then(|| tr("Portal.StorePage.DetailsMissing"));
    let (ring, ring_color) = if missing {
        (px(2.), theme.danger)
    } else {
        (px(1.), theme.border)
    };
    let group = SharedString::from(format!("store-card-group-{index}"));
    let focus_ring = theme.primary;
    let menu_install = Rc::clone(&on_install);
    let on_report = data.on_report;
    let menu_report = Rc::clone(&on_report);
    let more = has_menu.then(|| render_more(index, menu_state, can_report, &on_install, &on_report, group.clone()));
    let card = div()
        .id(("store-card", index))
        .group(group)
        .track_focus(&data.focus)
        .focus_visible(move |style| style.border_2().border_color(focus_ring))
        .debug_selector(move || format!("store-card-{index}"))
        .relative()
        .flex_none()
        .w(width)
        .h(px(CARD_HEIGHT))
        .rounded(px(8.))
        .border(ring)
        .border_color(ring_color)
        .bg(theme.secondary)
        .overflow_hidden()
        .role(if clickable { Role::Button } else { Role::Image })
        .on_hover(move |hovered, window, cx| on_hover(*hovered, window, cx))
        .when(idle, |card| card.cursor_pointer())
        // A click on the card, and on the cloud button inside it, installs; the page ignores it while it installs.
        .when(clickable, |card| {
            card.on_click(move |_, window, cx| on_install(window, cx))
        })
        .when_some(label, |card, label| card.aria_label(label))
        .when_some(reason.clone(), |card, reason| {
            // The accessible description and the tooltip say why the card has no title.
            card.aria_description(reason.clone())
                .tooltip(move |window, cx| Tooltip::new(reason.clone()).build(window, cx))
        })
        .child(cover_layer(cover, theme))
        // The preview plays above the static cover, which stays underneath.
        .when_some(data.preview, |card, image| {
            card.child(
                img(image)
                    .id(("store-card-preview", index))
                    .debug_selector(move || format!("store-card-preview-{index}"))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
        })
        .children(strip)
        .children(install)
        .when(incompatible, |card| card.child(render_incompatible(index, cx)))
        .children(more)
        .when(missing, |card| {
            // The install control is a circle at the top end; here it shows the warning glyph and does nothing.
            card.child(
                div()
                    .id(("store-card-warning", index))
                    .debug_selector(move || format!("store-card-warning-{index}"))
                    .absolute()
                    .top(px(8.))
                    .inset_end(px(INSTALL_END))
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(black().opacity(0.55))
                    .child(
                        Icon::new(IconName::TriangleAlert)
                            .with_size(px(16.))
                            .text_color(theme.danger),
                    ),
            )
        });
    if has_menu {
        // The menu opens on a right click at the pointer and, while the card has the focus, on Shift+F10 and the Menu key.
        card.context_menu(move |menu, _, _| card_menu(menu, index, menu_state, can_report, &menu_install, &menu_report))
            .into_any_element()
    } else {
        card.into_any_element()
    }
}

/// How far from the end edge the install control, the warning glyph and the incompatible pill sit: the 8 px inset and the More
/// button's 32 px hit area.
const INSTALL_END: f32 = 40.;

/// The red pill of a theme that needs a newer Sucrose (legacy `StoreCard.VersionTip`), where the install control would be.
fn render_incompatible(index: usize, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let tip = tr("Portal.StoreCard.VersionTip");
    let label = tip.clone();
    div()
        .id(("store-card-incompatible", index))
        .debug_selector(move || format!("store-incompatible-{index}"))
        .absolute()
        .top(px(12.))
        .inset_end(px(INSTALL_END))
        .flex()
        .items_center()
        .justify_center()
        .h(px(24.))
        .px_2()
        .rounded_full()
        .bg(theme.danger)
        .text_color(theme.danger_foreground)
        .role(Role::Image)
        .aria_label(label)
        .child(Icon::new(IconName::PackageX).with_size(px(14.)))
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
}

/// The More button: a 32 px hit area at the end edge holding a 28 px circle. It shows while the card is hovered or has the focus
/// and opens the card menu below it, aligned to the end edge.
fn render_more(
    index: usize,
    state: MenuInstall,
    can_report: bool,
    on_install: &InstallHandler,
    on_report: &ReportHandler,
    group: SharedString,
) -> Div {
    let tip = tr("Portal.MainWindow.MenuOtherOptionsTip");
    let on_install = Rc::clone(on_install);
    let on_report = Rc::clone(on_report);
    div()
        .debug_selector(move || format!("store-more-{index}"))
        .absolute()
        .top(px(8.))
        .inset_end(px(8.))
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .child(
            Button::new(("store-card-more", index))
                .ghost()
                .small()
                .rounded_full()
                .bg(black().opacity(0.55))
                .icon(Icon::new(IconName::EllipsisVertical).text_color(white()))
                .tooltip(tip.clone())
                .accessibility_label(tip)
                .opacity(0.)
                .group_hover(group, |style| style.opacity(1.))
                .focus_visible(|style| style.opacity(1.))
                .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                    card_menu(menu, index, state, can_report, &on_install, &on_report)
                }),
        )
}

/// The install control: a 32 px hit area at the top end holding a 28 px circle (black at 55 %, an image-overlay exception to the
/// theme tokens). It has no click of its own, so a click on it is a click on the card.
fn render_install(index: usize, control: InstallControl, title: &SharedString, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let (name, glyph, tint, tip) = match control {
        InstallControl::Idle => (
            "idle",
            IconName::CloudDownload,
            white(),
            tr_with("Portal.StorePage.Install", &[("title", title)]),
        ),
        InstallControl::Running { percent } => (
            "ring",
            IconName::Download,
            white(),
            tr_with(
                "Portal.StorePage.Installing",
                &[("title", title), ("percent", &percent.to_string())],
            ),
        ),
        InstallControl::Added => (
            "added",
            IconName::CloudCheck,
            theme.success,
            tr("Portal.StorePage.Added"),
        ),
        InstallControl::Failed => (
            "failed",
            IconName::CloudOff,
            theme.danger,
            tr_with("Portal.StorePage.Failed", &[("title", title)]),
        ),
    };
    let group = SharedString::from(format!("store-card-group-{index}"));
    let selector = format!("store-install-{name}-{index}");
    let tooltip = tip.clone();
    let glyph = Icon::new(glyph).with_size(px(16.)).text_color(tint);
    let circle = match control {
        InstallControl::Running { percent } => ProgressCircle::new(("store-install-ring", index))
            .value(f32::from(percent))
            .color(theme.primary)
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .child(glyph)
            .into_any_element(),
        _ => div()
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(black().opacity(0.55))
            .child(glyph)
            .into_any_element(),
    };
    div()
        .id(("store-card-install", index))
        .debug_selector(move || selector.clone())
        .absolute()
        .top(px(8.))
        .inset_end(px(INSTALL_END))
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        // The idle button shows only while the card is hovered or has the focus; the other states always show.
        .when(control == InstallControl::Idle, |control| {
            control.opacity(0.).group_hover(group, |style| style.opacity(1.))
        })
        .role(Role::Image)
        .aria_label(tip)
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .child(circle)
}
