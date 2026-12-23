//! The warning before Background Image is turned on over a picture the OS cannot bring back (D-25, UI-SPEC "Desktop
//! features"): on macOS an Aerial or dynamic wallpaper, which the public call cannot set again. The one way to the request
//! is Turn On Background Image; Keep It Off, which has the focus when the dialog opens, Escape and a click outside send
//! nothing and the switch stays off. Over any other picture, and on Windows, the switch acts at once and never opens this.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::*;

use super::{Question, ask};
use crate::{i18n::tr, theme};

/// The Background Image warning.
pub struct BackgroundImageDialog;

impl BackgroundImageDialog {
    /// Asks whether to turn Background Image on. `on_confirm` runs after the dialog closed, and only when Turn On
    /// Background Image was chosen.
    pub fn open(window: &mut Window, cx: &mut App, on_confirm: impl Fn(&mut Window, &mut App) + 'static) {
        let question = Question {
            title: "Portal.WallpaperSettingPage.BackgroundImage.Aerial.Title",
            body: Rc::new(|cx| {
                theme::row()
                    .w_full()
                    .gap_3()
                    .items_start()
                    .child(
                        div().flex_none().child(
                            Icon::new(IconName::TriangleAlert)
                                .with_size(px(16.))
                                .text_color(theme::warning_colors(cx).icon),
                        ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .child(tr("Portal.WallpaperSettingPage.BackgroundImage.Aerial.Body")),
                    )
                    .into_any_element()
            }),
            keep: (
                "background-keep",
                "Portal.WallpaperSettingPage.BackgroundImage.Aerial.KeepOff",
            ),
            confirm: (
                "background-confirm",
                "Portal.WallpaperSettingPage.BackgroundImage.Aerial.TurnOn",
            ),
        };
        ask(question, window, cx, on_confirm);
    }
}
