//! The consent window (D-42, D-45, 05-56). A Portal whose service reports no answer to the data question asks it once its
//! Welcome arrived: Automatic Error Reporting and Share Usage Statistics, both off, and the two ways out. Save My Choice sends
//! one [ SettingChange::DataConsent ] with the switches as shown. Ask Me Later, Escape, the close mark and a click outside
//! send nothing: closing the window is never an answer, nothing is sent meanwhile and the window opens again at the next
//! Portal start (SVC-05, SVC-06). The window never preselects a switch. Once the service broadcasts the answer the window is
//! not opened again; [`close`] ends one that is still open.

use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::DialogId,
    switch::Switch,
    v_flex,
};
use gpui_kit::*;
use sucrose_ipc::portal::{PortalRequest, PortalSettings, SettingChange};

use super::{DIALOG_WIDTH, body, footer, open_link, urls};
use crate::{
    i18n::tr,
    ipc::ServiceLink,
    theme::{self, Mirror as _},
};

/// Whether the Portal asks the data question now: the service has no answer and the window is one the user sees. A Portal
/// started for the tray's Customize Wallpaper ( `--editor-only` ) stays hidden and does not ask (planner proposal P1).
pub fn should_ask(settings: &PortalSettings, hidden: bool) -> bool {
    !settings.consent_answered && !hidden
}

/// The window that is open now, if any: the Portal never opens a second one over it.
#[derive(Default)]
struct Open(Option<DialogId>);

impl Global for Open {}

/// Whether the consent window is open.
pub fn is_open(cx: &App) -> bool {
    cx.try_global::<Open>().is_some_and(|open| open.0.is_some())
}

/// Closes the consent window if it is open: the service broadcast the answer.
pub fn close(window: &mut Window, cx: &mut App) {
    if let Some(id) = cx.try_global::<Open>().and_then(|open| open.0) {
        cx.set_global(Open(None));
        window.close_dialog_by_id(id, cx);
    }
}

/// The two switches of the window and what they show: both start off.
#[derive(Default)]
pub struct ConsentForm {
    telemetry: bool,
    exception: bool,
}

impl ConsentForm {
    /// The switches as shown: (Share Usage Statistics, Automatic Error Reporting).
    pub fn values(&self) -> (bool, bool) {
        (self.telemetry, self.exception)
    }
}

/// One switch row of the data question: the title and the description of the Other page row, its hint and an optional
/// extra line under it, the switch at the start edge of a right-to-left layout and at the end of a left-to-right one.
fn data_row(id: &'static str, key: &'static str, extra: Option<SharedString>, switch: Switch, cx: &App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let mut texts = v_flex()
        .flex_1()
        .min_w_0()
        .gap_1()
        .text_start()
        .child(div().text_sm().font_semibold().child(tr(key)))
        .child(
            div()
                .text_xs()
                .text_color(muted)
                .child(tr(&format!("{key}.Description"))),
        )
        .child(div().text_xs().text_color(muted).child(tr(&format!("{key}.Hint"))));
    if let Some(extra) = extra {
        texts = texts.child(div().text_xs().text_color(muted).child(extra));
    }
    theme::row()
        .w_full()
        .gap_4()
        .items_center()
        .child(texts)
        .child(div().flex_none().debug_selector(move || id.to_owned()).child(switch))
        .into_any_element()
}

impl Render for ConsentForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let report = Switch::new("consent-report-switch")
            .checked(self.exception)
            .accessibility_label(tr("Portal.OtherSettingPage.ReportData"))
            .on_click(cx.listener(|this, value: &bool, _, cx| {
                this.exception = *value;
                cx.notify();
            }));
        let statistics = Switch::new("consent-statistics-switch")
            .checked(self.telemetry)
            .accessibility_label(tr("Portal.OtherSettingPage.StatisticsData"))
            .on_click(cx.listener(|this, value: &bool, _, cx| {
                this.telemetry = *value;
                cx.notify();
            }));
        v_flex()
            .gap_3()
            .text_start()
            .child(div().text_sm().child(tr("Portal.Consent.Body")))
            .child(data_row(
                "consent-report",
                "Portal.OtherSettingPage.ReportData",
                None,
                report,
                cx,
            ))
            .child(data_row(
                "consent-statistics",
                "Portal.OtherSettingPage.StatisticsData",
                Some(tr("Portal.Consent.SearchText")),
                statistics,
                cx,
            ))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr("Portal.Consent.Note")),
            )
            .child(
                div().flex().child(
                    Button::new("consent-policy")
                        .debug_selector(|| "consent-policy".to_string())
                        .link()
                        .label(tr("Portal.Consent.Policy"))
                        .on_click(|_, _, cx| open_link(urls::PRIVACY_POLICY, cx)),
                ),
            )
    }
}

/// Sends the answer with the switches as shown and closes the window.
fn save(form: &Entity<ConsentForm>, link: &ServiceLink, window: &mut Window, cx: &mut App) {
    let (telemetry, exception) = form.read(cx).values();
    cx.set_global(Open(None));
    window.close_dialog(cx);
    tracing::info!(telemetry, exception, "the data question was answered");
    link.send(PortalRequest::Change(SettingChange::DataConsent {
        telemetry,
        exception,
    }));
}

/// Closes the window without an answer.
fn later(window: &mut Window, cx: &mut App) {
    cx.set_global(Open(None));
    window.close_dialog(cx);
    tracing::info!("the data question was left for later");
}

/// Opens the window, unless it is open already. The first control takes the focus when it opens; nothing is on.
pub fn open_consent(link: ServiceLink, window: &mut Window, cx: &mut App) {
    if is_open(cx) {
        return;
    }
    let form = cx.new(|_| ConsentForm::default());
    let save_focus = cx.focus_handle();
    let id = window.open_dialog(cx, move |dialog, window, _cx| {
        let (button_form, button_link) = (form.clone(), link.clone());
        let (enter_form, enter_link, enter_on) = (form.clone(), link.clone(), save_focus.clone());
        dialog
            .title(tr("Portal.Consent.Title"))
            .w(px(DIALOG_WIDTH))
            .child(body(window, [form.clone().into_any_element()]))
            // Enter is the dialog's own action, which a focused button never sees: it answers only while Save My Choice
            // holds the focus, so an Enter nobody aimed at it never stores an answer.
            .on_ok(move |_, window, cx| {
                if enter_on.is_focused(window) {
                    save(&enter_form, &enter_link, window, cx);
                }
                false
            })
            // Escape, the close mark and a click outside are no answer.
            .on_close(|_, _, cx| {
                cx.set_global(Open(None));
                tracing::info!("the data question was left for later");
            })
            .footer(
                footer()
                    .child(
                        Button::new("consent-later")
                            .debug_selector(|| "consent-later".to_string())
                            .outline()
                            .label(tr("Portal.Consent.Later"))
                            .on_click(|_, window, cx| later(window, cx)),
                    )
                    .child(
                        Button::new("consent-save")
                            .debug_selector(|| "consent-save".to_string())
                            .primary()
                            .label(tr("Portal.Consent.Save"))
                            .track_focus(&save_focus)
                            .on_click(move |_, window, cx| save(&button_form, &button_link, window, cx)),
                    ),
            )
    });
    cx.set_global(Open(Some(id)));
}
