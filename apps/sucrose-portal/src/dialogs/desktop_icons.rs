//! The question before the Hide desktop icons checkbox changes anything on macOS (D-42, UI-SPEC "Desktop features"):
//! macOS applies the change by restarting Finder, which closes the open Finder windows for a moment, so it is asked every
//! time, for hiding and for showing. The one way to the request is the primary button; the other button, which has the
//! focus when the dialog opens, Escape and a click outside send nothing. Windows applies the change at once and never
//! opens this.

use std::rc::Rc;

use gpui_kit::*;

use super::{Question, ask};
use crate::i18n::tr;

/// The Finder restart dialog.
pub struct DesktopIconsDialog;

impl DesktopIconsDialog {
    /// Asks about hiding the desktop icons (`hide`) or showing them. `on_confirm` runs after the dialog closed, and only
    /// when the primary button was chosen.
    pub fn open(hide: bool, window: &mut Window, cx: &mut App, on_confirm: impl Fn(&mut Window, &mut App) + 'static) {
        let (title, text, keep, confirm) = if hide {
            (
                "Portal.WallpaperSettingPage.DesktopIcons.Confirm.HideTitle",
                "Portal.WallpaperSettingPage.DesktopIcons.Confirm.HideBody",
                "Portal.WallpaperSettingPage.DesktopIcons.Confirm.HideKeep",
                "Portal.WallpaperSettingPage.DesktopIcons.Confirm.HideButton",
            )
        } else {
            (
                "Portal.WallpaperSettingPage.DesktopIcons.Confirm.ShowTitle",
                "Portal.WallpaperSettingPage.DesktopIcons.Confirm.ShowBody",
                "Portal.WallpaperSettingPage.DesktopIcons.Confirm.ShowKeep",
                "Portal.WallpaperSettingPage.DesktopIcons.Confirm.ShowButton",
            )
        };
        let question = Question {
            title,
            body: Rc::new(move |_| div().text_sm().child(tr(text)).into_any_element()),
            keep: ("icons-keep", keep),
            confirm: ("icons-confirm", confirm),
        };
        ask(question, window, cx, on_confirm);
    }
}
