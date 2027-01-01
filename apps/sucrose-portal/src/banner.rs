//! The banners between the header row and the content, full width, 8 x 16 padding, their texts wrapping instead of being
//! cut: the connection banner (UI-SPEC E6), the notice banners of the service, the rule banner of the Performance tab and
//! the permission banner (06-UI-SPEC "Permission note").

use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use sucrose_core::settings::RuleCondition;
use sucrose_ipc::portal::{NoticeKindView, NoticesView, PermissionCause, PortalRequest, RuleState, RuntimeState};
use sucrose_platform::LocalStamp;

use crate::{
    i18n::{self, tr, tr_with},
    ipc::ConnectionState,
    settings::{
        performance::rule_keys,
        row::{NoteClick, NoteLook, note_box, note_button},
    },
    theme::{self, Mirror as _},
};

/// How many notice banners stack under the connection banner at most (UI-SPEC), the permission banner among them.
const MAX_BANNERS: usize = 2;

/// The banner for `state`, or nothing while the Portal is connected. `on_retry` runs when the user presses Try Again,
/// which only the failed state offers.
pub fn connection_banner(
    state: ConnectionState,
    on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Option<AnyElement> {
    let (alert, retry) = match state {
        ConnectionState::Connected => return None,
        ConnectionState::Connecting => (
            Alert::info("connection-banner", tr("Portal.Connection.Connecting")),
            false,
        ),
        ConnectionState::Lost { .. } => (Alert::info("connection-banner", tr("Portal.Connection.Lost")), false),
        // Only the failure uses the error look: the destructive color is for what the user has to act on.
        ConnectionState::Failed => (Alert::error("connection-banner", tr("Portal.Connection.Failed")), true),
    };
    Some(
        theme::row()
            .w_full()
            .text_start()
            .px_4()
            .py_2()
            .gap_3()
            .items_center()
            .child(alert.flex_1())
            .when(retry, |row| {
                row.child(
                    Button::new("connection-retry")
                        .label(tr("Portal.Connection.TryAgain"))
                        .on_click(on_retry),
                )
            })
            .into_any_element(),
    )
}

/// The sentence of the rule banner (D-27): what the rule did and what holds the wallpaper, or nothing while no rule acts
/// or the service did not name the condition. The text comes only from the condition enum the service sends, through
/// fixed localized titles; nothing from a theme or a process enters it (T-04-151).
pub fn rule_banner_text(rule: RuleState, condition: Option<RuleCondition>) -> Option<SharedString> {
    let action_key = match rule {
        RuleState::None => return None,
        RuleState::Paused => "Portal.LibraryCard.Paused",
        RuleState::Closed => "Portal.LibraryCard.Closed",
    };
    let condition = tr(rule_keys(condition?).0);
    Some(tr_with(
        "Portal.PerformanceSettingPage.Banner",
        &[("action", &tr(action_key)), ("condition", &condition)],
    ))
}

/// The rule banner for the Performance tab (UI-SPEC E11): an info alert between the header and the content, full width,
/// 8 x 16 padding, wrapping its text. Nothing while no rule acts.
pub fn rule_banner(runtime: Option<&RuntimeState>) -> Option<AnyElement> {
    let runtime = runtime?;
    let text = rule_banner_text(runtime.rule, runtime.rule_condition)?;
    Some(
        theme::row()
            .w_full()
            .text_start()
            .px_4()
            .py_2()
            .child(Alert::info("rule-banner", text).flex_1())
            .into_any_element(),
    )
}

/// A notice banner (SVC-05, D-31) under the connection banner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeBanner {
    /// The service stopped unexpectedly and was started again; `report_saved` adds the sentence that a report was saved.
    Service { report_saved: bool },
    /// The renderer of one or more monitors used up its restart budget: the first monitor, and how many there are.
    Renderer { first: String, count: usize },
}

/// What a notice banner offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeButton {
    /// Create Log Bundle: the save dialog, then `CreateLogBundle`.
    CreateLogBundle,
    /// Dismiss Notice.
    Dismiss(NoticeKindView),
    /// Start Wallpaper Again (the primary button of the renderer notice).
    StartAgain,
}

impl NoticeButton {
    /// The localized label.
    pub fn label(self) -> SharedString {
        tr(match self {
            Self::CreateLogBundle => "Portal.Crash.LogBundle",
            Self::Dismiss(_) => "Portal.Crash.Dismiss",
            Self::StartAgain => "Portal.Crash.StartAgain",
        })
    }

    /// The request the button sends at once; Create Log Bundle sends none (it first asks where to save, see
    /// [`bundle_request`]).
    pub fn request(self) -> Option<PortalRequest> {
        match self {
            Self::CreateLogBundle => None,
            Self::Dismiss(kind) => Some(PortalRequest::DismissNotice(kind)),
            Self::StartAgain => Some(PortalRequest::StartWallpaperAgain),
        }
    }
}

impl NoticeBanner {
    /// The kind a Dismiss Notice of this banner clears.
    pub fn kind(&self) -> NoticeKindView {
        match self {
            Self::Service { .. } => NoticeKindView::Service,
            Self::Renderer { .. } => NoticeKindView::Renderer,
        }
    }

    /// The sentence: the service notice, with "A report was saved." only when a report was; the renderer notice naming the first
    /// monitor, with "Monitors affected: {count}" (label plus number) when several gave up.
    pub fn text(&self) -> String {
        match self {
            Self::Service { report_saved } => {
                let mut text = tr("Portal.Crash.ServiceNotice").to_string();
                if *report_saved {
                    text.push(' ');
                    text.push_str(&tr("Portal.Crash.ServiceReport"));
                }
                text
            }
            Self::Renderer { first, count } => {
                let mut text = tr_with("Portal.Crash.RendererNotice", &[("monitor", first)]).to_string();
                if *count > 1 {
                    text.push(' ');
                    text.push_str(&tr_with("Portal.Crash.RendererMore", &[("count", &count.to_string())]));
                }
                text
            }
        }
    }

    /// The buttons, in the order they are drawn from the start edge: the primary one first for the renderer notice.
    pub fn buttons(&self) -> Vec<NoticeButton> {
        let dismiss = NoticeButton::Dismiss(self.kind());
        match self {
            Self::Service { .. } => vec![NoticeButton::CreateLogBundle, dismiss],
            Self::Renderer { .. } => vec![NoticeButton::StartAgain, dismiss],
        }
    }
}

/// The notice banners the service's notices lead to: the service notice, then the renderer notice. At most two stack, so the
/// connection banner above them and the page below keep their room (UI-SPEC).
pub fn notice_banners(view: &NoticesView) -> Vec<NoticeBanner> {
    let mut banners = Vec::new();
    if let Some(service) = view.service {
        banners.push(NoticeBanner::Service {
            report_saved: service.report_saved,
        });
    }
    if let Some(first) = view.monitors.first() {
        banners.push(NoticeBanner::Renderer {
            first: first.clone(),
            count: view.monitors.len(),
        });
    }
    banners
}

/// Which cause the permission banner names now, if it is drawn (UI-SPEC "Permission note", the banner form): `causes`
/// are what the service told, `dismissed` is Dismiss Notice, and with `notices` banners already there a permission
/// banner would be one too many.
pub fn permission_banner(causes: &[PermissionCause], dismissed: bool, notices: usize) -> Option<PermissionCause> {
    if dismissed || notices >= MAX_BANNERS {
        return None;
    }
    causes
        .contains(&PermissionCause::SystemAudioDenied)
        .then_some(PermissionCause::SystemAudioDenied)
}

/// The sentence of a cause, as the banner and the notes on the settings pages say it.
pub fn permission_text(cause: PermissionCause) -> SharedString {
    match cause {
        PermissionCause::SystemAudioDenied => {
            let denied = tr("Portal.Permission.SystemAudio.Denied");
            // macOS tells a running program nothing new after the switch (06-PROBE.md d_preflight_live `stale`).
            let reopen = tr("Portal.Permission.Reopen");
            SharedString::from(i18n::composed_line(&format!("{denied} {reopen}")))
        }
        // These have no banner: their notes stand at the rows they belong to (06-69).
        PermissionCause::InputMonitoringNotAsked => tr("Portal.Permission.InputMonitoring.Info"),
        PermissionCause::InputMonitoringDenied => tr("Portal.Permission.InputMonitoring.Denied"),
        PermissionCause::AccessibilityMissing => tr("Portal.Permission.Accessibility.Info"),
        PermissionCause::AccessibilityGranted => tr("Portal.Permission.Accessibility.On"),
        PermissionCause::RevealDesktop => tr("Portal.Permission.RevealDesktop.Info"),
    }
}

/// The banner of a cause: the Warning note across the content, with Dismiss Notice and the button that opens the pane
/// of the cause at its end edge. It stands in the margin of the notice banners.
pub fn permission_notice(cause: PermissionCause, on_dismiss: NoteClick, on_open: NoteClick, cx: &App) -> AnyElement {
    let dismiss = div()
        .flex_none()
        .debug_selector(|| "permission-banner-dismiss".to_owned())
        .child(note_button("permission-banner-dismiss", tr("Portal.Crash.Dismiss"), on_dismiss).ghost())
        .into_any_element();
    let open = div()
        .flex_none()
        .debug_selector(|| "permission-banner-button".to_owned())
        .child(
            note_button(
                "permission-banner-button",
                tr("Portal.Permission.OpenSettings"),
                on_open,
            )
            .outline(),
        )
        .into_any_element();
    theme::row()
        .w_full()
        .px_4()
        .py_2()
        .child(note_box(
            "permission-banner",
            NoteLook::Warning,
            permission_text(cause),
            vec![dismiss, open],
            true,
            cx,
        ))
        .into_any_element()
}

/// The name the save dialog offers for a log bundle made at `stamp`: the legacy `sucrose_log_yyyyMMdd_HHmmss.zip`.
pub fn bundle_file_name(stamp: LocalStamp) -> String {
    format!(
        "sucrose_log_{:04}{:02}{:02}_{:02}{:02}{:02}.zip",
        stamp.year, stamp.month, stamp.day, stamp.hour, stamp.minute, stamp.second
    )
}

/// The request that writes the log bundle to `path`, the person's own choice in the save dialog.
pub fn bundle_request(path: String) -> PortalRequest {
    PortalRequest::CreateLogBundle { path }
}

/// One notice banner: Warning style like the connection banner (8 x 16 padding, the text, then the buttons at the end edge).
/// `on_press` runs with the button that was pressed.
pub fn notice_banner(
    banner: &NoticeBanner,
    index: usize,
    on_press: impl Fn(NoticeButton, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let primary = matches!(banner, NoticeBanner::Renderer { .. });
    let buttons = banner.buttons().into_iter().enumerate().map(|(position, button)| {
        let on_press = on_press.clone();
        let base = Button::new(("notice-button", index * 4 + position))
            .label(button.label())
            .on_click(move |_: &ClickEvent, window, cx| on_press(button, window, cx));
        if button == NoticeButton::StartAgain && primary {
            base.primary()
        } else {
            base.ghost()
        }
    });
    theme::row()
        .debug_selector(move || format!("notice-banner-{index}"))
        .w_full()
        .text_start()
        .px_4()
        .py_2()
        .gap_3()
        .items_center()
        .child(Alert::warning(("notice-banner", index), banner.text()).flex_1())
        .children(buttons)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use sucrose_core::settings::RuleCondition;
    use sucrose_ipc::portal::{
        NoticeKindView, NoticesView, PermissionCause, PortalRequest, RuleState, ServiceNoticeView,
    };
    use sucrose_platform::LocalStamp;

    use super::{
        NoticeBanner, NoticeButton, bundle_file_name, bundle_request, notice_banners, permission_banner,
        rule_banner_text,
    };

    fn many() -> NoticesView {
        NoticesView {
            service: Some(ServiceNoticeView { report_saved: false }),
            monitors: vec!["DISPLAY1".to_owned(), "DISPLAY2".to_owned(), "DISPLAY3".to_owned()],
        }
    }

    #[test]
    fn notice_banners_stack_under_the_connection_banner_two_at_most() {
        let banners = notice_banners(&many());
        assert_eq!(
            banners.len(),
            2,
            "the service notice and one merged renderer notice, never more"
        );
        assert!(matches!(banners[0], NoticeBanner::Service { .. }));
        assert!(matches!(banners[1], NoticeBanner::Renderer { .. }));
        assert!(notice_banners(&NoticesView::default()).is_empty());
        let only_monitors = NoticesView {
            service: None,
            monitors: vec!["DISPLAY2".to_owned()],
        };
        assert_eq!(notice_banners(&only_monitors).len(), 1);
    }

    #[test]
    fn the_audio_banner_shows_while_refused_and_never_as_the_third() {
        let refused = [PermissionCause::SystemAudioDenied];
        for notices in [0, 1] {
            assert_eq!(
                permission_banner(&refused, false, notices),
                Some(PermissionCause::SystemAudioDenied),
                "beside {notices} notices"
            );
        }
        assert_eq!(permission_banner(&refused, false, 2), None, "never the third banner");
        assert_eq!(permission_banner(&refused, true, 0), None, "dismissed");
        assert_eq!(permission_banner(&[], false, 0), None, "no cause");
    }

    #[test]
    fn only_the_refused_sound_has_a_banner() {
        let others = [
            PermissionCause::InputMonitoringNotAsked,
            PermissionCause::InputMonitoringDenied,
            PermissionCause::AccessibilityMissing,
            PermissionCause::AccessibilityGranted,
            PermissionCause::RevealDesktop,
        ];
        for cause in others {
            assert_eq!(permission_banner(&[cause], false, 0), None, "{cause:?}");
        }
        // Beside a refused sound they neither take its place nor count as notices.
        let mut all = others.to_vec();
        all.insert(0, PermissionCause::SystemAudioDenied);
        let backwards: Vec<PermissionCause> = all.iter().rev().copied().collect();
        for causes in [&all, &backwards] {
            for notices in [0, 1] {
                assert_eq!(
                    permission_banner(causes, false, notices),
                    Some(PermissionCause::SystemAudioDenied),
                    "beside {notices} notices"
                );
            }
            assert_eq!(permission_banner(causes, false, 2), None);
        }
    }

    #[test]
    fn notice_service_banner_offers_create_log_bundle_and_dismiss() {
        let plain = NoticeBanner::Service { report_saved: false };
        assert_eq!(
            plain.text(),
            "Sucrose's background service stopped unexpectedly and was restarted. Your wallpapers were started again."
        );
        let saved = NoticeBanner::Service { report_saved: true };
        assert_eq!(
            saved.text(),
            "Sucrose's background service stopped unexpectedly and was restarted. Your wallpapers were started again. A report was saved."
        );
        for banner in [plain, saved] {
            assert_eq!(
                banner.buttons(),
                [
                    NoticeButton::CreateLogBundle,
                    NoticeButton::Dismiss(NoticeKindView::Service)
                ]
            );
        }
        assert_eq!(NoticeButton::CreateLogBundle.label().as_ref(), "Create Log Bundle");
        assert_eq!(
            NoticeButton::Dismiss(NoticeKindView::Service).label().as_ref(),
            "Dismiss Notice"
        );
        assert_eq!(
            NoticeButton::CreateLogBundle.request(),
            None,
            "the save dialog comes first"
        );
        assert_eq!(
            bundle_file_name(LocalStamp {
                year: 2026,
                month: 12,
                day: 9,
                hour: 7,
                minute: 5,
                second: 3
            }),
            "sucrose_log_20261209_070503.zip"
        );
        assert_eq!(
            bundle_request("C:\\a.zip".to_owned()),
            PortalRequest::CreateLogBundle {
                path: "C:\\a.zip".to_owned()
            }
        );
    }

    #[test]
    fn notice_renderer_banner_names_the_first_monitor_and_the_count() {
        let one = NoticeBanner::Renderer {
            first: "DISPLAY1".to_owned(),
            count: 1,
        };
        assert_eq!(
            one.text(),
            "The wallpaper on DISPLAY1 stopped after it crashed three times in a minute."
        );
        let banners = notice_banners(&many());
        assert_eq!(
            banners[1].text(),
            "The wallpaper on DISPLAY1 stopped after it crashed three times in a minute. Monitors affected: 3"
        );
        assert_eq!(
            banners[1].buttons(),
            [
                NoticeButton::StartAgain,
                NoticeButton::Dismiss(NoticeKindView::Renderer)
            ]
        );
        assert_eq!(NoticeButton::StartAgain.label().as_ref(), "Start Wallpaper Again");
    }

    #[test]
    fn notice_dismiss_and_start_again_send_their_requests() {
        let banners = notice_banners(&many());
        for (banner, kind) in [
            (&banners[0], NoticeKindView::Service),
            (&banners[1], NoticeKindView::Renderer),
        ] {
            assert_eq!(banner.kind(), kind);
            assert_eq!(
                NoticeButton::Dismiss(banner.kind()).request(),
                Some(PortalRequest::DismissNotice(kind))
            );
        }
        assert_eq!(
            NoticeButton::StartAgain.request(),
            Some(PortalRequest::StartWallpaperAgain)
        );
    }

    #[test]
    fn banner_names_the_action_and_the_condition_and_promises_recovery() {
        assert_eq!(
            rule_banner_text(RuleState::Paused, Some(RuleCondition::Processor))
                .as_deref()
                .map(str::to_owned),
            Some("Paused: Processor Usage. Playback continues when it recovers.".to_owned())
        );
        assert_eq!(
            rule_banner_text(RuleState::Closed, Some(RuleCondition::Lock))
                .as_deref()
                .map(str::to_owned),
            Some("Closed: Session Lock. Playback continues when it recovers.".to_owned())
        );
    }

    #[test]
    fn banner_is_absent_without_an_active_rule_or_without_its_condition() {
        assert!(rule_banner_text(RuleState::None, None).is_none());
        assert!(rule_banner_text(RuleState::None, Some(RuleCondition::Memory)).is_none());
        assert!(rule_banner_text(RuleState::Paused, None).is_none());
    }

    #[test]
    fn banner_and_tray_name_the_same_condition_in_english() {
        // The tray tooltip uses RuleCondition::title; the banner uses the localized row title, which must read the same.
        for condition in RuleCondition::ORDER {
            let text = rule_banner_text(RuleState::Paused, Some(condition)).expect("a named condition has a banner");
            assert!(
                text.contains(condition.title()),
                "{text} does not name {}",
                condition.title()
            );
        }
    }
}
