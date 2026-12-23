//! Modal dialogs of the Portal (UI-SPEC "Dialogs", E11): Help, About, the tray hint, the Move Library confirmation, the theme report and the Create Theme dialog. They are 480 px wide (About 560),
//! 12 px radius, with a title and actions that stay fixed while the body scrolls. Links open in the OS browser; every
//! target is an https address that is part of the build, never read from settings or themes (T-03-42).
//!
//! Rows put their parts in a `theme::row` (icon, text, trailing mark), never by left and right geometry, so a dialog
//! mirrors for Arabic and Hebrew (D-23, UI-SPEC E4 RTL row). The action footer keeps the primary action at the right
//! edge in both directions, which is the start edge of a right-to-left layout (UI-SPEC Dialogs), see [`footer`].

pub mod about;
pub mod background_image;
pub mod consent;
pub mod create;
pub mod cycling;
pub mod desktop_icons;
pub mod display;
pub mod edit;
pub mod help;
pub mod import;
pub mod install;
pub mod lock_screen;
pub mod move_library;
pub mod priority;
pub mod report;
pub mod restart;
pub mod review;
pub mod tray_hint;
pub mod update;

use std::{cell::Cell, rc::Rc};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::DialogFooter,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::{
    i18n::tr,
    theme::{self, Mirror as _},
};

/// Width of Help and the tray hint (UI-SPEC).
pub const DIALOG_WIDTH: f32 = 480.0;
/// Width of About (UI-SPEC).
pub const ABOUT_WIDTH: f32 = 560.0;
/// The clearance a dialog keeps from the window height (UI-SPEC E11 overflow row).
const WINDOW_CLEARANCE: f32 = 64.0;
/// What the fixed parts of a dialog take: title, actions, padding and gaps, with some air.
const FIXED_CHROME: f32 = 160.0;
/// The body never shrinks below this, however small the window.
const MIN_BODY_HEIGHT: f32 = 96.0;

/// The links the Portal opens. All are https and fixed at build time (the legacy values of `Url.cs`).
pub mod urls {
    /// The official web page.
    pub const OFFICIAL: &str = "https://sucrose.dev";
    /// The source code.
    pub const REPOSITORY: &str = "https://github.com/Taiizor/Sucrose";
    /// The documentation (the repository wiki).
    pub const DOCUMENTATION: &str = "https://github.com/Taiizor/Sucrose/wiki";
    /// The discussions.
    pub const DISCUSSIONS: &str = "https://github.com/Taiizor/Sucrose/discussions";
    /// The issue form.
    pub const REPORT: &str = "https://github.com/Taiizor/Sucrose/issues/new/choose";
    /// The release notes of one version; the tag is `v{version}`.
    pub const RELEASE_TAG: &str = "https://github.com/Taiizor/Sucrose/releases/tag";
    /// The list of releases: what Open Release Page of the Update window opens when no version is known.
    pub const RELEASES: &str = "https://github.com/Taiizor/Sucrose/releases";
    /// The contributors.
    pub const CONTRIBUTORS: &str = "https://github.com/Taiizor";
    /// The terms of service.
    pub const TERMS_OF_SERVICE: &str = "https://github.com/Taiizor/Sucrose/blob/develop/.github/TERMS_OF_SERVICE.md";
    /// The privacy policy.
    pub const PRIVACY_POLICY: &str = "https://github.com/Taiizor/Sucrose/blob/develop/.github/PRIVACY_POLICY.md";
    /// The code of conduct.
    pub const CODE_OF_CONDUCT: &str = "https://github.com/Taiizor/Sucrose/blob/develop/.github/CODE_OF_CONDUCT.md";
}

/// The most the body of a dialog may take in a window of this height: the dialog as a whole stays 64 px short of the
/// window, and the fixed parts keep their space (UI-SPEC E11 overflow row).
pub fn body_max_height(window_height: f32) -> f32 {
    (window_height - WINDOW_CLEARANCE - FIXED_CHROME).max(MIN_BODY_HEIGHT)
}

/// Whether the Portal is registered with the service, as the dialogs see it (the app sets it with every event of the link). A
/// dialog that sends a request and waits for the answer reads it first: with the link down the request is dropped and no
/// answer would come. Unset (a test with no app) it reads as up.
#[derive(Default)]
struct LinkUp(Option<bool>);

impl Global for LinkUp {}

/// The app tells the dialogs that the link to the service came up or went down.
pub fn set_link_up(up: bool, cx: &mut App) {
    cx.set_global(LinkUp(Some(up)));
}

/// Whether the link to the service is up (see [`set_link_up`]).
pub fn link_up(cx: &App) -> bool {
    cx.try_global::<LinkUp>().and_then(|link| link.0).unwrap_or(true)
}

/// Opens a link in the OS browser. GPUI reports no result for it, so when the OS cannot open the link nothing on screen
/// changes; the attempt is logged so a missing browser can be traced (UI-SPEC E4/E11 error row).
pub fn open_link(url: &str, cx: &mut App) {
    tracing::info!(url, "opening a link in the browser");
    cx.open_url(url);
}

/// The footer of a dialog: its actions in the order they are given, flush with the right edge, so the last (primary) action
/// is the rightmost. UI-SPEC Dialogs: the primary sits at the start edge of a right-to-left layout and at the end edge of a
/// left-to-right one, which is the right edge in both. gpui-component's footer would move the group to the left in a
/// right-to-left language, so a plain row is set over it. Every dialog footer of the Portal is built from this; the scan
/// test of `theme.rs` fails on a `DialogFooter::new()` in any other file.
pub fn footer() -> DialogFooter {
    DialogFooter::new().flex_row().justify_end()
}

/// The footer with the one primary Close action.
pub fn close_footer(label: SharedString) -> DialogFooter {
    footer().child(
        Button::new("dialog-close")
            .primary()
            .label(label)
            .on_click(|_, window, cx| window.close_dialog(cx)),
    )
}

/// The scrolling body of a dialog: its height is capped by [`body_max_height`], the title and the footer stay put.
pub fn body(window: &Window, rows: impl IntoIterator<Item = AnyElement>) -> impl IntoElement {
    let cap = body_max_height(f32::from(window.viewport_size().height));
    v_flex()
        .gap_2()
        .max_h(px(cap))
        .text_start()
        .children(rows)
        .overflow_y_scrollbar()
}

/// A question the Portal asks before it changes something on the desktop: a title, a body and two buttons, the one that
/// changes nothing and the one that goes on.
struct Question {
    title: &'static str,
    /// Built for every frame the dialog is shown.
    body: Rc<dyn Fn(&App) -> AnyElement>,
    /// The id of the button that changes nothing (also its mark for the view tests) and the key of its label.
    keep: (&'static str, &'static str),
    /// The id of the primary button and the key of its label.
    confirm: (&'static str, &'static str),
}

/// What the primary button of a [`Question`] runs.
type Confirmed = Rc<dyn Fn(&mut Window, &mut App)>;

/// Opens `question`. `on_confirm` runs after the dialog closed, when the primary button is pressed; the other button,
/// Escape and a click outside only close it. The focus starts on the button that changes nothing, and Enter acts on the
/// focused button only (see the Priority confirmation, `priority.rs`, for why each of these is done this way). The two
/// buttons take a second line when their texts do not fit on one.
fn ask(question: Question, window: &mut Window, cx: &mut App, on_confirm: impl Fn(&mut Window, &mut App) + 'static) {
    let on_confirm: Confirmed = Rc::new(on_confirm);
    let keep_focus = cx.focus_handle();
    let confirm_focus = cx.focus_handle();
    let focus_pending = Rc::new(Cell::new(true));
    window.open_dialog(cx, move |dialog, window, cx| {
        if focus_pending.replace(false) {
            let keep_focus = keep_focus.clone();
            window.on_next_frame(move |window, cx| {
                window.focus(&keep_focus, cx);
            });
        }
        let (on_click, on_enter) = (on_confirm.clone(), on_confirm.clone());
        let enter_on = confirm_focus.clone();
        let (keep_id, keep_label) = question.keep;
        let (confirm_id, confirm_label) = question.confirm;
        dialog
            .title(tr(question.title))
            .w(px(DIALOG_WIDTH))
            .child(body(window, [(question.body)(cx)]))
            .on_ok(move |_, window, cx| {
                let confirmed = enter_on.is_focused(window);
                window.close_dialog(cx);
                if confirmed {
                    on_enter(window, cx);
                }
                false
            })
            .footer(
                footer()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new(keep_id)
                            .debug_selector(move || keep_id.to_string())
                            .outline()
                            .label(tr(keep_label))
                            .track_focus(&keep_focus)
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new(confirm_id)
                            .debug_selector(move || confirm_id.to_string())
                            .primary()
                            .label(tr(confirm_label))
                            .track_focus(&confirm_focus)
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                on_click(window, cx);
                            }),
                    ),
            )
    });
}

/// One link row: icon, title, optional description and the open-in-browser mark. It is a button, so the keyboard reaches
/// it. The title is underlined when the row is a plain link without a description (About).
pub fn link_row(
    id: &'static str,
    icon: IconName,
    title: SharedString,
    description: Option<SharedString>,
    url: String,
    underline: bool,
    cx: &App,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    Button::new(id)
        .ghost()
        .w_full()
        .h_auto()
        .py_2()
        .on_click(move |_, _, cx| open_link(&url, cx))
        .child(
            theme::row()
                .w_full()
                .gap_3()
                .items_center()
                .child(div().flex_none().child(Icon::new(icon)))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .whitespace_normal()
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .when(underline, Styled::underline)
                                .child(title),
                        )
                        .when_some(description, |column, description| {
                            column.child(div().text_xs().text_color(muted).child(description))
                        }),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(muted)
                        .child(Icon::new(IconName::ExternalLink).small()),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{MIN_BODY_HEIGHT, body_max_height, urls};

    const ALL: &[&str] = &[
        urls::OFFICIAL,
        urls::REPOSITORY,
        urls::DOCUMENTATION,
        urls::DISCUSSIONS,
        urls::REPORT,
        urls::RELEASE_TAG,
        urls::RELEASES,
        urls::CONTRIBUTORS,
        urls::TERMS_OF_SERVICE,
        urls::PRIVACY_POLICY,
        urls::CODE_OF_CONDUCT,
    ];

    #[test]
    fn every_link_is_a_plain_https_address() {
        for url in ALL {
            assert!(url.starts_with("https://"), "{url}");
            assert!(!url.contains(char::is_whitespace), "{url}");
            assert!(!url.contains('@'), "{url} carries credentials");
            assert!(
                !url.contains('?') && !url.contains('#'),
                "{url} has a query or fragment"
            );
        }
    }

    #[test]
    fn the_body_leaves_the_dialog_sixty_four_pixels_short_of_the_window() {
        assert_eq!(body_max_height(600.0), 600.0 - 64.0 - 160.0);
        assert!(body_max_height(600.0) + 160.0 <= 600.0 - 64.0);
    }

    #[test]
    fn a_tiny_window_still_leaves_a_scrollable_body() {
        assert_eq!(body_max_height(100.0), MIN_BODY_HEIGHT);
        assert_eq!(body_max_height(0.0), MIN_BODY_HEIGHT);
    }

    #[gpui_kit::test]
    fn rtl_dialog_footer_puts_primary_at_start(cx: &mut gpui_kit::TestAppContext) {
        use super::footer;
        use crate::i18n;
        use gpui_kit::component::button::{Button, ButtonVariants as _};
        use gpui_kit::{AppContext as _, Context, IntoElement, Render, Window, base::Root, div, px, size};
        use gpui_kit::{InteractiveElement as _, ParentElement as _, Styled as _};
        use sucrose_core::language::{Language, Source};

        /// A window root that shows a two button footer: Cancel, then the primary action.
        struct Footed;

        impl Render for Footed {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().w(px(480.)).child(
                    footer()
                        .child(
                            div()
                                .debug_selector(|| "footer-cancel".to_string())
                                .child(Button::new("cancel").label("Cancel")),
                        )
                        .child(
                            div()
                                .debug_selector(|| "footer-primary".to_string())
                                .child(Button::new("ok").primary().label("OK")),
                        ),
                )
            }
        }

        let parts = |code: &str, cx: &mut gpui_kit::TestAppContext| {
            cx.update(gpui_kit::init);
            cx.update(|cx| {
                let language = Language::from_code(code).expect("one of the 25 languages");
                i18n::apply_language(language, Source::Settings, cx);
            });
            let (_, window) = cx.add_window_view(|window, cx| {
                let footed = cx.new(|_| Footed);
                Root::new(footed, window, cx)
            });
            window.simulate_resize(size(px(600.), px(200.)));
            window.run_until_parked();
            ["footer-cancel", "footer-primary"].map(|name| {
                window
                    .debug_bounds(name)
                    .unwrap_or_else(|| panic!("the footer has {name}"))
            })
        };
        // UI-SPEC Dialogs: the primary action is at the start edge in a right-to-left layout, which is the right edge, where
        // it is in a left-to-right one: the footer stays flush right with the primary last.
        for code in ["EN", "AR", "HE"] {
            let [cancel, primary] = parts(code, cx);
            assert!(
                cancel.right() <= primary.left(),
                "{code}: Cancel, then the primary {cancel:?} {primary:?}"
            );
            assert!(
                (f32::from(primary.right()) - 480.).abs() < 0.5,
                "{code}: the primary is flush with the right edge {primary:?}"
            );
        }
    }
}
