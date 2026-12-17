//! The Theme Reporting dialog (STOR-05, D-020, UI-SPEC "Report dialog" and "Report states"): opened from the Report Theme item of a
//! store card's menu. It follows the legacy flow: the person picks a reason, gives a contact email and writes notes; Send Report asks the
//! service to check whether this identity may report (the check) and then to post the report, and the dialog shows each step the
//! service reports: Checking and Sending with a spinner, then Sent (only Close stays), Limit reached, Check failed, Failed (with the
//! server's status when it answered one) or Offline.
//!
//! Nothing is sent without the click on Send Report, which is enabled only for a valid email (the legacy `IsMail` rule) and notes that
//! are not blank and at most 2500 characters. Escape and Close are blocked only while a request is in flight. The email and the notes
//! are the person's own words: they go to the service in the one request and are never logged.

use std::sync::Arc;

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    select::Select,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_ipc::portal::{PortalRequest, ReportReasonView, ReportStateView, StoreCardRef};

use super::{DIALOG_WIDTH, body, footer};
use crate::{
    i18n::{tr, tr_with},
    ipc::ServiceLink,
    settings::row::{Choice, ChoiceSelect, choice_select},
    theme::{self, Mirror as _},
};

/// The most characters the server takes in the notes (counted in UTF-16 code units, as the server counts).
pub const MAX_NOTES: usize = 2500;
/// The most characters the server takes in the email.
pub const MAX_EMAIL: usize = 250;
/// The height of the notes field (UI-SPEC).
const NOTES_HEIGHT: f32 = 112.0;
/// The thumbnail of the title row (UI-SPEC).
const THUMB_SIZE: (f32, f32) = (56.0, 36.0);

/// Whether `text` is an email address by the legacy rule `^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$` (ASCII only; the
/// last dot of the domain starts a top-level part of at least two letters).
pub fn is_mail(text: &str) -> bool {
    let Some((local, domain)) = text.split_once('@') else {
        return false;
    };
    let local_ok = !local.is_empty()
        && local
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._%+-".contains(&byte));
    let Some((host, top)) = domain.rsplit_once('.') else {
        return false;
    };
    let host_ok = !host.is_empty()
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-');
    let top_ok = top.len() >= 2 && top.bytes().all(|byte| byte.is_ascii_alphabetic());
    local_ok && host_ok && top_ok
}

/// The length the server counts: UTF-16 code units.
pub fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Whether the email field shows its error: something is typed and it is not an address (or is longer than the server takes).
pub fn email_error(email: &str) -> bool {
    let email = email.trim();
    !email.is_empty() && (!is_mail(email) || units(email) > MAX_EMAIL)
}

/// Whether the notes field shows its error: only blanks are typed, or the text is longer than the server takes.
pub fn notes_error(notes: &str) -> bool {
    (!notes.is_empty() && notes.trim().is_empty()) || units(notes) > MAX_NOTES
}

/// Where the dialog is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The form is open for editing; nothing was asked of the service yet.
    Editing,
    /// The service asks the server whether this identity may report.
    Checking,
    /// The report is being sent.
    Sending,
    /// The server took the report; only Close stays.
    Sent,
    /// The check was refused.
    LimitReached,
    /// The check could not be made.
    CheckFailed,
    /// The report was not sent or was refused (the server's status when it answered one).
    Failed(Option<u16>),
    /// The server cannot be reached.
    Offline,
    /// The link to the service is down: a request would be dropped and no answer would come. The form stays editable and Send Report waits
    /// for the link.
    Lost,
}

impl Phase {
    /// The phase a state of the service puts the dialog in.
    pub fn from_view(view: ReportStateView) -> Self {
        match view {
            ReportStateView::Checking => Self::Checking,
            ReportStateView::Sending => Self::Sending,
            ReportStateView::Sent => Self::Sent,
            ReportStateView::LimitReached => Self::LimitReached,
            ReportStateView::CheckFailed => Self::CheckFailed,
            ReportStateView::Failed { status } => Self::Failed(status),
            ReportStateView::Offline => Self::Offline,
        }
    }

    /// Whether a request is in flight: Escape, Close and Send Report are blocked.
    pub fn in_flight(self) -> bool {
        matches!(self, Self::Checking | Self::Sending)
    }

    /// Whether the fields can be edited and Send Report can be pressed: not while a request runs and not after the report was sent.
    pub fn open(self) -> bool {
        !self.in_flight() && self != Self::Sent
    }

    /// Whether the dialog shows an error line in the status area.
    pub fn is_error(self) -> bool {
        matches!(
            self,
            Self::LimitReached | Self::CheckFailed | Self::Failed(_) | Self::Offline | Self::Lost
        )
    }

    /// The text of the status area; none while the form waits for the click.
    pub fn line(self) -> Option<SharedString> {
        match self {
            Self::Editing => None,
            Self::Checking => Some(tr("Portal.ThemeReport.Reporter.Checking")),
            Self::Sending => Some(tr("Portal.ThemeReport.Reporter.Sending")),
            Self::Sent => Some(tr("Portal.ThemeReport.Sent")),
            Self::LimitReached => Some(tr("Portal.ThemeReport.Reporter.Checking.Status")),
            Self::CheckFailed => Some(tr("Portal.ThemeReport.Reporter.Checking.Error")),
            Self::Failed(None) => Some(tr("Portal.ThemeReport.Reporter.Sending.Error")),
            Self::Failed(Some(status)) => Some(tr_with(
                "Portal.ThemeReport.Reporter.Sending.Errored",
                &[("reason", &status.to_string())],
            )),
            Self::Offline => Some(tr("Portal.ThemeReport.Reporter.Network")),
            Self::Lost => Some(tr("Portal.Connection.Lost")),
        }
    }
}

/// Whether Send Report can be pressed: the phase allows it, the email is an address and the notes are not blank and not too long.
pub fn can_send(phase: Phase, email: &str, notes: &str) -> bool {
    let email = email.trim();
    phase.open() && is_mail(email) && units(email) <= MAX_EMAIL && !notes.trim().is_empty() && units(notes) <= MAX_NOTES
}

/// The legacy key of the text of a reason.
pub fn reason_key(reason: ReportReasonView) -> String {
    format!("Portal.Enum.ReportThemeType.{}", reason.tag())
}

/// The form: the title row, the three fields, the consequence line and the status area.
pub struct ReportForm {
    card: StoreCardRef,
    title: SharedString,
    thumbnail: Option<Arc<RenderImage>>,
    link: ServiceLink,
    reason: ChoiceSelect<ReportReasonView>,
    email: Entity<InputState>,
    notes: Entity<TextareaState>,
    phase: Phase,
    /// Whether the Portal is registered with the service: with the link down Send Report waits.
    connected: bool,
    _subscriptions: Vec<Subscription>,
}

impl ReportForm {
    fn new(
        card: StoreCardRef,
        title: SharedString,
        thumbnail: Option<Arc<RenderImage>>,
        link: ServiceLink,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let connected = super::link_up(cx);
        let items = ReportReasonView::ALL
            .iter()
            .map(|reason| Choice::new(*reason, tr(&reason_key(*reason))))
            .collect();
        let reason = choice_select(items, Some(&ReportReasonView::Other), window, cx);
        let email = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr("Portal.ThemeReport.Reporter.Contact.Placeholder"))
                .validate(|text, _| units(text) <= MAX_EMAIL)
        });
        let notes = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(5)
                .placeholder(tr("Portal.ThemeReport.Reporter.Description.Placeholder"))
        });
        let subscriptions = vec![
            cx.subscribe(&email, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe(&notes, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        Self {
            card,
            title,
            thumbnail,
            link,
            reason,
            email,
            notes,
            phase: if connected { Phase::Editing } else { Phase::Lost },
            connected,
            _subscriptions: subscriptions,
        }
    }

    /// The phase the dialog is in.
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Follows a state of the service.
    pub fn set_phase(&mut self, phase: Phase, cx: &mut Context<Self>) {
        self.phase = phase;
        cx.notify();
    }

    /// The reason the select shows.
    pub fn chosen_reason(&self, cx: &App) -> ReportReasonView {
        self.reason
            .read(cx)
            .selected_value()
            .copied()
            .unwrap_or(ReportReasonView::Other)
    }

    /// The link to the service came up or went down. Down: a check or an upload in flight has no answer coming (the service has no
    /// report to answer after a reconnect), so the dialog leaves the waiting state with the lost-connection line and the form is
    /// editable again; up: that line goes.
    pub fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
        self.connected = connected;
        if !connected && (self.phase.in_flight() || self.phase == Phase::Editing) {
            self.phase = Phase::Lost;
        } else if connected && self.phase == Phase::Lost {
            self.phase = Phase::Editing;
        }
        cx.notify();
    }

    /// Whether Send Report can be pressed now.
    pub fn can_send(&self, cx: &App) -> bool {
        self.connected && can_send(self.phase, &self.email.read(cx).value(), &self.notes.read(cx).value())
    }

    /// The click on Send Report: the service is asked once; the fields lock while it works.
    pub fn send(&mut self, cx: &mut Context<Self>) {
        if !self.can_send(cx) {
            return;
        }
        self.phase = Phase::Checking;
        self.link.send(PortalRequest::ReportTheme {
            card: self.card.clone(),
            reason: self.chosen_reason(cx),
            email: self.email.read(cx).value().trim().to_owned(),
            notes: self.notes.read(cx).value().to_string(),
        });
        cx.notify();
    }

    /// The focus handle of the reason select.
    pub fn reason_focus(&self, cx: &App) -> FocusHandle {
        self.reason.read(cx).focus_handle(cx)
    }
}

impl Render for ReportForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, danger, success, secondary) =
            (theme.muted_foreground, theme.danger, theme.success, theme.secondary);
        let accent = theme.primary;
        let editable = self.phase.open();
        let email = self.email.read(cx).value();
        let notes = self.notes.read(cx).value();
        let thumb = {
            let frame = div()
                .debug_selector(|| "report-thumbnail".to_string())
                .flex_none()
                .w(px(THUMB_SIZE.0))
                .h(px(THUMB_SIZE.1))
                .rounded(px(4.))
                .overflow_hidden()
                .bg(secondary);
            match &self.thumbnail {
                Some(image) => frame.child(img(image.clone()).size_full().object_fit(ObjectFit::Cover)),
                None => frame,
            }
        };
        let title_row = theme::row().gap_3().items_center().child(thumb).child(
            div()
                .flex_1()
                .min_w_0()
                .text_sm()
                .font_semibold()
                .truncate()
                .child(theme::own_direction(&self.title)),
        );
        let error_line = |text: SharedString, selector: &'static str| {
            div()
                .debug_selector(move || selector.to_string())
                .text_xs()
                .text_color(danger)
                .child(text)
        };
        let reason = v_flex()
            .gap_1()
            .child(div().text_sm().child(tr("Portal.ThemeReport.Reporter.Description")))
            .child(
                div()
                    .debug_selector(|| "report-reason".to_string())
                    .w_full()
                    .child(Select::new(&self.reason).disabled(!editable)),
            );
        let email_field = v_flex()
            .gap_1()
            .child(
                div()
                    .debug_selector(|| "report-email".to_string())
                    .child(Input::new(&self.email).disabled(!editable)),
            )
            .when(email_error(&email), |column| {
                column.child(error_line(tr("Portal.ThemeReport.Error.Email"), "report-email-error"))
            });
        let count = units(&notes);
        let notes_field = v_flex()
            .gap_1()
            .child(
                theme::row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .child(tr("Portal.ThemeReport.Reporter.Description.Text")),
                    )
                    .child(
                        div()
                            .debug_selector(|| "report-counter".to_string())
                            .text_xs()
                            .text_color(if count > MAX_NOTES { danger } else { muted })
                            .child(format!("{count}/{MAX_NOTES}")),
                    ),
            )
            .child(
                div()
                    .debug_selector(|| "report-notes".to_string())
                    .child(Textarea::new(&self.notes).h(px(NOTES_HEIGHT)).disabled(!editable)),
            )
            .when(notes_error(&notes), |column| {
                column.child(error_line(tr("Portal.ThemeReport.Error.Notes"), "report-notes-error"))
            });
        let status = self.phase.line().map(|line| {
            let color = if self.phase.is_error() {
                danger
            } else if self.phase == Phase::Sent {
                success
            } else {
                muted
            };
            theme::row()
                .debug_selector(|| "report-status".to_string())
                .gap_2()
                .items_center()
                .text_xs()
                .text_color(color)
                .when(self.phase.in_flight(), |row| {
                    row.child(Spinner::new().with_size(px(16.)).color(accent))
                })
                .child(div().flex_1().min_w_0().whitespace_normal().child(line))
        });
        body(
            window,
            [v_flex()
                .gap_3()
                .text_start()
                .child(title_row)
                .child(reason)
                .child(email_field)
                .child(notes_field)
                .child(
                    div()
                        .debug_selector(|| "report-consequence".to_string())
                        .text_xs()
                        .text_color(muted)
                        .child(tr("Portal.ThemeReport.Consequence")),
                )
                .children(status)
                .into_any_element()],
        )
    }
}

/// The footer: Close, and Send Report while the report is not sent. It follows the form.
pub struct ReportFooter {
    form: Entity<ReportForm>,
    _observation: Subscription,
}

impl ReportFooter {
    fn new(form: Entity<ReportForm>, cx: &mut Context<Self>) -> Self {
        let observation = cx.observe(&form, |_, _, cx| cx.notify());
        Self {
            form,
            _observation: observation,
        }
    }
}

impl Render for ReportFooter {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (phase, can_send) = {
            let form = self.form.read(cx);
            (form.phase(), form.can_send(cx))
        };
        let sent = phase == Phase::Sent;
        let close_form = self.form.clone();
        let send_form = self.form.clone();
        let close = Button::new("report-close")
            .debug_selector(|| "report-close".to_string())
            .label(tr("Portal.ThemeReport.Close"))
            .disabled(phase.in_flight())
            .on_click(move |_, window, cx| {
                if close_form.read(cx).phase().in_flight() {
                    return;
                }
                cx.set_global(Open(None));
                window.close_dialog(cx);
            });
        let mut actions = footer();
        if sent {
            actions = actions.child(close.primary());
        } else {
            actions = actions.child(close.outline()).child(
                Button::new("report-send")
                    .debug_selector(|| "report-send".to_string())
                    .primary()
                    .label(tr("Portal.ThemeReport.Reporter.Report"))
                    .disabled(!can_send)
                    .on_click(move |_, _, cx| {
                        send_form.update(cx, |form, cx| form.send(cx));
                    }),
            );
        }
        actions
    }
}

/// The dialog that is open, if any: the Portal's event handler routes the service's states to it.
#[derive(Default)]
struct Open(Option<WeakEntity<ReportForm>>);

impl Global for Open {}

/// Opens the report dialog for the store theme `card` (its title and the cover the page shows). Nothing is asked of the service until
/// Send Report is pressed. One report dialog is open at a time: a second call while one is open does nothing.
pub fn open_report(
    card: StoreCardRef,
    title: SharedString,
    thumbnail: Option<Arc<RenderImage>>,
    link: ServiceLink,
    window: &mut Window,
    cx: &mut App,
) {
    if cx
        .try_global::<Open>()
        .and_then(|open| open.0.as_ref())
        .is_some_and(|form| form.upgrade().is_some())
    {
        return;
    }
    let form = cx.new(|cx| ReportForm::new(card, title, thumbnail, link, window, cx));
    let footer_entity = cx.new(|cx| ReportFooter::new(form.clone(), cx));
    cx.set_global(Open(Some(form.downgrade())));
    let focus = form.read(cx).reason_focus(cx);
    let (cancel_form, ok_form) = (form.clone(), form.clone());
    window.open_dialog(cx, move |dialog, _window, _cx| {
        let (cancel_form, ok_form) = (cancel_form.clone(), ok_form.clone());
        dialog
            .title(tr("Portal.ThemeReport.Title"))
            .w(px(DIALOG_WIDTH))
            // Escape and a click outside close the dialog unless a request is in flight.
            .on_cancel(move |_, _, cx| !cancel_form.read(cx).phase().in_flight())
            // Enter sends the report when the form is valid; it never closes the dialog.
            .on_ok(move |_, _, cx| {
                ok_form.update(cx, |form, cx| form.send(cx));
                false
            })
            .on_close(|_, _, cx| cx.set_global(Open(None)))
            .child(form.clone())
            .footer(footer_entity.clone())
    });
    window.on_next_frame(move |window, cx| window.focus(&focus, cx));
}

/// The link to the service came up or went down: an open report dialog follows it (down, it stops waiting).
pub fn set_connected(connected: bool, cx: &mut App) {
    let Some(form) = cx
        .try_global::<Open>()
        .and_then(|open| open.0.as_ref())
        .and_then(WeakEntity::upgrade)
    else {
        return;
    };
    form.update(cx, |form, cx| form.set_connected(connected, cx));
}

/// The service reported a state of the report: the open dialog follows it. With no report dialog open the state is ignored (the person
/// closed it).
pub fn on_state(view: ReportStateView, cx: &mut App) {
    let Some(form) = cx
        .try_global::<Open>()
        .and_then(|open| open.0.as_ref())
        .and_then(WeakEntity::upgrade)
    else {
        return;
    };
    form.update(cx, |form, cx| form.set_phase(Phase::from_view(view), cx));
}

#[cfg(test)]
mod tests {
    use crossbeam_channel::Receiver;
    use gpui_kit::{
        AppContext as _, Context, IntoElement, Render, TestAppContext, VisualTestContext, Window, base::Root, div, px,
        size,
    };
    use sucrose_core::language::{Language, Source};
    use sucrose_ipc::portal::{PortalRequest, ReportReasonView, ReportStateView, StoreCardRef};

    use super::{Open, Phase, can_send, email_error, is_mail, notes_error, on_state, open_report, reason_key};
    use crate::{i18n, ipc::ServiceLink, theme};

    /// The window root of the tests: the dialog layer sits in the Root, the dialog is opened from outside.
    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn card() -> StoreCardRef {
        StoreCardRef {
            category: "Category".to_owned(),
            key: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
        }
    }

    /// A window with the report dialog open in `code` (English, Arabic, ...), and the requests the dialog sends.
    fn report_window<'a>(
        cx: &'a mut TestAppContext,
        code: &str,
    ) -> (&'a mut VisualTestContext, Receiver<PortalRequest>) {
        cx.update(gpui_kit::init);
        cx.update(theme::install);
        cx.update(|cx| {
            i18n::apply_language(
                Language::from_code(code).expect("one of the 25 languages"),
                Source::Settings,
                cx,
            )
        });
        let (link, requests) = ServiceLink::recording();
        let (_, window) = cx.add_window_view(|window, cx| {
            let host = cx.new(|_| Host);
            Root::new(host, window, cx)
        });
        window.simulate_resize(size(px(700.), px(900.)));
        window.update(|window, cx| open_report(card(), "A Title".into(), None, link, window, cx));
        settle(window);
        (window, requests)
    }

    fn settle(window: &mut VisualTestContext) {
        window.executor().advance_clock(std::time::Duration::from_secs(1));
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        window.run_until_parked();
        window.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
        });
        window.run_until_parked();
    }

    fn dialog_open(window: &mut VisualTestContext) -> bool {
        use gpui_kit::component::WindowExt as _;
        window.run_until_parked();
        window.executor().advance_clock(std::time::Duration::from_secs(1));
        window.run_until_parked();
        window.update(|window, cx| window.has_active_dialog(cx))
    }

    fn click(window: &mut VisualTestContext, selector: &'static str) {
        let bounds = window
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("no element marked {selector}"));
        window.simulate_click(bounds.center(), gpui_kit::Modifiers::none());
        window.run_until_parked();
    }

    fn form(window: &mut VisualTestContext) -> gpui_kit::Entity<super::ReportForm> {
        window.update(|_, cx| {
            cx.try_global::<Open>()
                .and_then(|open| open.0.as_ref())
                .and_then(gpui_kit::WeakEntity::upgrade)
                .expect("a report dialog is open")
        })
    }

    /// Types the two fields without a key press (the values are set, the form is told).
    fn fill(window: &mut VisualTestContext, email: &str, notes: &str) {
        let form = form(window);
        window.update(|window, cx| {
            let (email_state, notes_state) = {
                let form = form.read(cx);
                (form.email.clone(), form.notes.clone())
            };
            email_state.update(cx, |state, cx| state.set_value(email.to_owned(), window, cx));
            notes_state.update(cx, |state, cx| state.set_value(notes.to_owned(), window, cx));
            form.update(cx, |_, cx| cx.notify());
        });
        settle(window);
    }

    fn requests(queue: &Receiver<PortalRequest>) -> Vec<PortalRequest> {
        queue.try_iter().collect()
    }

    #[test]
    fn report_the_legacy_email_rule_is_applied() {
        for good in ["a@b.co", "first.last+tag@sub-domain.example.org", "A_B%C@x1.io"] {
            assert!(is_mail(good), "{good}");
        }
        for bad in [
            "",
            "plain",
            "@b.co",
            "a@.co",
            "a@b",
            "a@b.c",
            "a@b.c1",
            "a b@c.de",
            "a@@b.co",
            "a@b.co.",
            "\u{fc}@b.co",
            "a@b\u{fc}.co",
        ] {
            assert!(!is_mail(bad), "{bad}");
        }
    }

    #[test]
    fn report_send_is_disabled_until_email_and_notes_are_valid() {
        let editing = Phase::Editing;
        assert!(!can_send(editing, "", ""));
        assert!(!can_send(editing, "a@b.co", ""), "notes missing");
        assert!(!can_send(editing, "a@b.co", "   \n "), "blank notes");
        assert!(!can_send(editing, "a@b", "Notes."), "not an address");
        assert!(can_send(editing, " a@b.co ", "Notes."), "the email is trimmed");
        assert!(can_send(editing, "a@b.co", &"n".repeat(2500)));
        assert!(!can_send(editing, "a@b.co", &"n".repeat(2501)));
        assert!(
            !can_send(editing, &format!("{}@b.co", "a".repeat(250)), "Notes."),
            "over 250"
        );
        for busy in [Phase::Checking, Phase::Sending, Phase::Sent] {
            assert!(!can_send(busy, "a@b.co", "Notes."), "{busy:?}");
        }
        for retry in [
            Phase::LimitReached,
            Phase::CheckFailed,
            Phase::Failed(Some(500)),
            Phase::Offline,
            Phase::Lost,
        ] {
            assert!(can_send(retry, "a@b.co", "Notes."), "{retry:?}");
        }
        assert!(email_error("a@b") && !email_error("") && !email_error("a@b.co"));
        assert!(notes_error("  ") && !notes_error("") && !notes_error("x") && notes_error(&"n".repeat(2501)));
    }

    /// WR-18: a check or an upload whose answer is lost with the link no longer locks the dialog, and Send Report waits for the link.
    #[gpui_kit::test]
    fn report_losing_the_link_unlocks_the_dialog_and_send_waits_for_it(cx: &mut TestAppContext) {
        let (window, queue) = report_window(cx, "EN");
        fill(window, "someone@example.com", "It breaks the rules.");
        click(window, "report-send");
        assert_eq!(form(window).read_with(window, |form, _| form.phase()), Phase::Checking);
        assert_eq!(requests(&queue).len(), 1);

        window.update(|_, cx| super::set_connected(false, cx));
        settle(window);
        assert_eq!(form(window).read_with(window, |form, _| form.phase()), Phase::Lost);
        click(window, "report-send");
        assert!(requests(&queue).is_empty(), "nothing is sent while the link is down");

        // The link is back: the line goes and the report can be sent again.
        window.update(|_, cx| super::set_connected(true, cx));
        settle(window);
        assert_eq!(form(window).read_with(window, |form, _| form.phase()), Phase::Editing);
        click(window, "report-send");
        assert_eq!(requests(&queue).len(), 1);

        // Down again during the check: Escape closes the dialog.
        window.update(|_, cx| super::set_connected(false, cx));
        settle(window);
        window.simulate_keystrokes("escape");
        assert!(!dialog_open(window));
    }

    /// WR-18: a dialog opened with the link down starts without a way to send.
    #[gpui_kit::test]
    fn report_opened_with_the_link_down_cannot_send(cx: &mut TestAppContext) {
        cx.update(|cx| crate::dialogs::set_link_up(false, cx));
        let (window, queue) = report_window(cx, "EN");
        assert_eq!(form(window).read_with(window, |form, _| form.phase()), Phase::Lost);
        fill(window, "someone@example.com", "It breaks the rules.");
        click(window, "report-send");
        assert!(requests(&queue).is_empty());
    }

    #[gpui_kit::test]
    fn report_send_sends_one_request_only_for_a_valid_form(cx: &mut TestAppContext) {
        let (window, queue) = report_window(cx, "EN");

        // Nothing is sent by opening the dialog, nor by pressing the disabled button.
        assert!(requests(&queue).is_empty());
        click(window, "report-send");
        assert!(
            requests(&queue).is_empty(),
            "Send Report is disabled with an empty form"
        );
        fill(window, "not an address", "Notes.");
        assert!(
            window.debug_bounds("report-email-error").is_some(),
            "the email error shows"
        );
        click(window, "report-send");
        assert!(requests(&queue).is_empty(), "an invalid email sends nothing");

        fill(window, " someone@example.com ", "It breaks the rules.");
        assert!(window.debug_bounds("report-email-error").is_none());
        click(window, "report-send");
        assert_eq!(
            requests(&queue),
            [PortalRequest::ReportTheme {
                card: card(),
                reason: ReportReasonView::Other,
                email: "someone@example.com".to_owned(),
                notes: "It breaks the rules.".to_owned(),
            }],
            "the reason starts on Other and the email is trimmed"
        );
        // The click in flight is the only one: the button is disabled and the status shows the spinner line.
        click(window, "report-send");
        assert!(requests(&queue).is_empty(), "one click sends one request");
        assert!(window.debug_bounds("report-status").is_some());
        assert_eq!(form(window).read_with(window, |form, _| form.phase()), Phase::Checking);
    }

    #[gpui_kit::test]
    fn report_notes_over_the_limit_show_the_error_and_block_the_send(cx: &mut TestAppContext) {
        let (window, queue) = report_window(cx, "EN");

        fill(window, "someone@example.com", &"n".repeat(2501));

        assert!(window.debug_bounds("report-notes-error").is_some());
        click(window, "report-send");
        assert!(requests(&queue).is_empty());
        fill(window, "someone@example.com", &"n".repeat(2500));
        assert!(window.debug_bounds("report-notes-error").is_none());
    }

    #[gpui_kit::test]
    fn report_close_is_blocked_while_sending(cx: &mut TestAppContext) {
        let (window, queue) = report_window(cx, "EN");
        fill(window, "someone@example.com", "Notes.");
        click(window, "report-send");
        assert_eq!(requests(&queue).len(), 1);

        for state in [ReportStateView::Checking, ReportStateView::Sending] {
            window.update(|_, cx| on_state(state, cx));
            settle(window);
            window.simulate_keystrokes("escape");
            assert!(dialog_open(window), "Escape does not close the dialog while {state:?}");
            click(window, "report-close");
            assert!(dialog_open(window), "Close does not close the dialog while {state:?}");
        }

        // An end state frees both.
        window.update(|_, cx| on_state(ReportStateView::LimitReached, cx));
        settle(window);
        assert!(window.debug_bounds("report-send").is_some(), "the person may try again");
        window.simulate_keystrokes("escape");
        assert!(
            !dialog_open(window),
            "Escape closes the dialog once nothing is in flight"
        );
    }

    #[gpui_kit::test]
    fn report_sent_leaves_only_close(cx: &mut TestAppContext) {
        let (window, queue) = report_window(cx, "EN");
        fill(window, "someone@example.com", "Notes.");
        click(window, "report-send");
        assert_eq!(requests(&queue).len(), 1);

        window.update(|_, cx| on_state(ReportStateView::Sent, cx));
        settle(window);

        assert!(
            window.debug_bounds("report-send").is_none(),
            "one click sends one report"
        );
        assert!(window.debug_bounds("report-close").is_some());
        assert!(window.debug_bounds("report-status").is_some(), "the Sent line shows");
        assert_eq!(form(window).read_with(window, |form, _| form.phase()), Phase::Sent);
        click(window, "report-close");
        assert!(!dialog_open(window));
        // A state that arrives after the dialog closed is ignored.
        window.update(|_, cx| on_state(ReportStateView::Failed { status: None }, cx));
        assert!(requests(&queue).is_empty());
    }

    #[gpui_kit::test]
    fn report_dialog_focuses_the_reason_first(cx: &mut TestAppContext) {
        let (window, _queue) = report_window(cx, "EN");
        let form = form(window);

        let focused = window.update(|window, cx| form.read(cx).reason_focus(cx).contains_focused(window, cx));

        assert!(focused, "the Reason select holds the focus when the dialog opens");
    }

    #[gpui_kit::test]
    fn report_every_text_resolves(cx: &mut TestAppContext) {
        cx.update(|cx| i18n::apply_language(Language::from_code("EN").expect("English"), Source::Settings, cx));
        let mut keys: Vec<String> = ReportReasonView::ALL.iter().map(|reason| reason_key(*reason)).collect();
        for key in [
            "Portal.ThemeReport.Title",
            "Portal.ThemeReport.Close",
            "Portal.ThemeReport.Consequence",
            "Portal.ThemeReport.Error.Email",
            "Portal.ThemeReport.Error.Notes",
            "Portal.ThemeReport.Reporter.Description",
            "Portal.ThemeReport.Reporter.Description.Text",
            "Portal.ThemeReport.Reporter.Description.Placeholder",
            "Portal.ThemeReport.Reporter.Contact.Placeholder",
            "Portal.ThemeReport.Reporter.Report",
            "Portal.StorePage.MenuReport",
        ] {
            keys.push(key.to_owned());
        }
        for key in &keys {
            let text = i18n::tr(key);
            assert!(
                !text.is_empty() && text.as_ref() != key.as_str(),
                "{key} has an English text"
            );
        }
        for phase in [
            Phase::Checking,
            Phase::Sending,
            Phase::Sent,
            Phase::LimitReached,
            Phase::CheckFailed,
            Phase::Failed(None),
            Phase::Failed(Some(500)),
            Phase::Offline,
            Phase::Lost,
        ] {
            let line = phase.line().expect("a phase after the click has a line");
            assert!(
                !line.contains("Portal.ThemeReport") && !line.contains("%{"),
                "{phase:?}: {line}"
            );
        }
        assert!(
            Phase::Failed(Some(500)).line().expect("line").contains("500"),
            "the server's status shows"
        );
        assert!(Phase::Editing.line().is_none());
    }

    #[gpui_kit::test]
    fn report_rtl_mirrors_and_keeps_the_footer(cx: &mut TestAppContext) {
        for code in ["EN", "AR", "HE"] {
            let (window, _queue) = report_window(cx, code);
            let mut bounds = |name: &'static str| {
                window
                    .debug_bounds(name)
                    .unwrap_or_else(|| panic!("{code}: no element marked {name}"))
            };
            let (thumb, reason) = (bounds("report-thumbnail"), bounds("report-reason"));
            let (close, send) = (bounds("report-close"), bounds("report-send"));
            // The title row starts at the start edge: left in English, right in Arabic and Hebrew.
            if code == "EN" {
                assert!(
                    (f32::from(thumb.left()) - f32::from(reason.left())).abs() < 1.0,
                    "{code}: {thumb:?} {reason:?}"
                );
            } else {
                assert!(
                    (f32::from(thumb.right()) - f32::from(reason.right())).abs() < 1.0,
                    "{code}: {thumb:?} {reason:?}"
                );
            }
            // The footer keeps Close, then the primary Send Report, flush with the right edge in every language.
            assert!(close.right() <= send.left(), "{code}: {close:?} {send:?}");
            assert!(
                f32::from(send.right()) > f32::from(reason.center().x),
                "{code}: Send Report is on the right half"
            );
            window.update(|window, cx| {
                use gpui_kit::component::WindowExt as _;
                window.close_dialog(cx);
                cx.set_global(Open(None));
            });
            settle(window);
        }
    }
}
