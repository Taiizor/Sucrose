//! The Priority startup confirmation (TRAY-04, D-36, UI-SPEC "Priority confirmation"). Priority startup writes the
//! machine-wide Windows sign-in setting behind a Windows permission prompt, so choosing it in the Startup select only
//! asks this question. Turn On Priority Startup is the one way to the request; Keep Current Startup, Escape and a click
//! outside the dialog all keep the stored mode and send nothing. The focus starts on Keep Current Startup, so a stray
//! Enter keeps the setting.

use std::{cell::Cell, rc::Rc};

use gpui_kit::component::{
    WindowExt as _,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::*;

use super::{DIALOG_WIDTH, body, footer};
use crate::i18n::tr;

/// What runs when one of the buttons, Escape or a click outside ends the dialog.
type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

/// The Priority confirmation dialog.
pub struct PriorityDialog;

impl PriorityDialog {
    /// Opens the dialog. `on_confirm` runs after the dialog closed, when Turn On Priority Startup is pressed;
    /// `on_keep` runs after it closed in any other way (Keep Current Startup, Escape, a click outside), so the caller
    /// can put the select back on the stored mode. Exactly one of the two runs. The dialog layer returns the focus to
    /// the control that raised it.
    pub fn open(
        window: &mut Window,
        cx: &mut App,
        on_confirm: impl Fn(&mut Window, &mut App) + 'static,
        on_keep: impl Fn(&mut Window, &mut App) + 'static,
    ) {
        let on_confirm: Handler = Rc::new(on_confirm);
        let on_keep: Handler = Rc::new(on_keep);
        let keep_focus = cx.focus_handle();
        let confirm_focus = cx.focus_handle();
        // The builder runs for every frame the dialog is shown; the focus moves once, on the first.
        let focus_pending = Rc::new(Cell::new(true));
        window.open_dialog(cx, move |dialog, window, _cx| {
            // Keep Current Startup is the focused button when the dialog opens (UI-SPEC Keyboard): the focus moves to
            // it in the frame after the dialog's first. Focusing the handle right after `open_dialog` gave the same
            // start in the view tests (docs/GPUI.md, the entry on a dialog's focus).
            if focus_pending.replace(false) {
                let keep_focus = keep_focus.clone();
                window.on_next_frame(move |window, cx| {
                    window.focus(&keep_focus, cx);
                });
            }
            let on_confirm = on_confirm.clone();
            let keep_button = on_keep.clone();
            let keep_dismiss = on_keep.clone();
            let (enter_confirm, enter_keep) = (on_confirm.clone(), on_keep.clone());
            let enter_on = confirm_focus.clone();
            dialog
                .title(tr("Portal.GeneralSettingPage.ApplicationStartup.PriorityConfirmTitle"))
                .w(px(DIALOG_WIDTH))
                .child(body(
                    window,
                    [div()
                        .text_sm()
                        .child(tr("Portal.GeneralSettingPage.ApplicationStartup.PriorityConfirmBody"))
                        .into_any_element()],
                ))
                // The dialog binds Enter to its own confirm action, which the focused button never sees, so Enter
                // activates the focused button here: Turn On Priority Startup only when it holds the focus, Keep
                // Current Startup in every other case, so an Enter nobody aimed never turns Priority on.
                .on_ok(move |_, window, cx| {
                    let confirmed = enter_on.is_focused(window);
                    window.close_dialog(cx);
                    if confirmed {
                        enter_confirm(window, cx);
                    } else {
                        enter_keep(window, cx);
                    }
                    false
                })
                // Escape and a click outside end here; the buttons close the dialog themselves.
                .on_close(move |_, window, cx| keep_dismiss(window, cx))
                .footer(
                    footer()
                        .child(
                            Button::new("priority-keep")
                                // The marks are for the view tests, which press the buttons with the pointer.
                                .debug_selector(|| "priority-keep".to_string())
                                .outline()
                                .label(tr("Portal.GeneralSettingPage.ApplicationStartup.Warning.Close"))
                                .track_focus(&keep_focus)
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    keep_button(window, cx);
                                }),
                        )
                        .child(
                            Button::new("priority-confirm")
                                .debug_selector(|| "priority-confirm".to_string())
                                .primary()
                                .label(tr("Portal.GeneralSettingPage.ApplicationStartup.PriorityConfirm"))
                                .track_focus(&confirm_focus)
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    on_confirm(window, cx);
                                }),
                        ),
                )
        });
    }
}
