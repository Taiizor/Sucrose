//! The pages of the setup window (05-88): the state of each page and how it is drawn. One page is shown at a time: start, consent,
//! progress, done, error. Every page is a column (logo, title, body, flexible space) with a footer row of buttons at the end edge: the
//! primary button is last in reading order, so first on the left in a right-to-left layout.

use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _,
    alert::Alert,
    button::{Button, ButtonVariants as _},
    progress::Progress,
    scroll::ScrollableElement as _,
    switch::Switch,
    v_flex,
};
use gpui_kit::*;

use super::{LOGO_ASSET, SetupWindow, StartText as _, State, row};
use crate::install::Stage;

/// What the start page offers, by what is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartKind {
    /// The classic C# app is installed: setup replaces it.
    Classic {
        /// The version this setup installs.
        version: String,
    },
    /// An older (or newer) Rust install is there: setup updates it.
    Older {
        /// The installed version.
        old: String,
        /// The version this setup installs.
        new: String,
    },
    /// The same version is installed: setup puts its files back.
    Same {
        /// The version.
        version: String,
    },
}

/// The start page: shown only when something is installed already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartPage {
    /// Which of the three variants it is.
    pub kind: StartKind,
    /// Whether the permission notice shows: a classic Priority startup entry exists, so Windows asks once.
    pub permission_notice: bool,
    /// Whether the runtime notice shows: the Visual C++ runtime is missing or too old, so Windows asks once to install it.
    pub runtime_notice: bool,
}

/// The consent page: the two switches, both off until the person turns one on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConsentPage {
    /// Automatic Error Reporting.
    pub error_reporting: bool,
    /// Share Usage Statistics.
    pub usage_statistics: bool,
}

/// The progress page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressPage {
    /// The title says Updating (an update started by the updater) instead of Installing.
    pub updating: bool,
    /// The stage the install is in, or none before the first one is reported.
    pub stage: Option<Stage>,
    /// How far the install is, 0 to 100.
    pub percent: u8,
    /// Whether the swap has started: Stop Setup is gone from then on.
    pub swap_started: bool,
}

impl ProgressPage {
    /// The page before the first stage.
    #[must_use]
    pub const fn new(updating: bool) -> Self {
        Self {
            updating,
            stage: None,
            percent: 0,
            swap_started: false,
        }
    }

    /// Whether Stop Setup is offered: only before the swap.
    #[must_use]
    pub const fn offers_stop(&self) -> bool {
        !self.swap_started
    }
}

/// The page of a finished install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DonePage {
    /// The version now installed.
    pub version: String,
    /// What went wrong after the install worked (a shortcut or the Apps and features entry); setup names it, nothing is rolled back.
    pub warnings: Vec<String>,
}

/// Why setup stopped; each variant has its own reason text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The setup file carries no readable package (every dev build).
    Damaged,
    /// Another setup holds the lock.
    AlreadyRunning,
    /// The package lacks a program the install needs.
    Incomplete,
    /// A file of the package is not what its list says.
    Package,
    /// A file or folder operation failed.
    Files,
    /// The running Sucrose could not be closed.
    Processes,
    /// The new version did not start; the previous one was put back.
    RolledBack,
    /// The prompt for the Windows sign-in setting was refused.
    PermissionRefused,
    /// A startup entry of the classic app could not be read.
    StartupUnreadable,
    /// Windows did not allow the Microsoft Visual C++ Runtime installer to run.
    RuntimeRefused,
    /// The Microsoft Visual C++ Runtime could not be installed; the page names the reason.
    RuntimeFailed,
}

impl ErrorKind {
    /// The key of the reason text.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Damaged => "Setup.Error.Damaged",
            Self::AlreadyRunning => "Setup.Error.AlreadyRunning",
            Self::Incomplete => "Setup.Error.Incomplete",
            Self::Package => "Setup.Error.Package",
            Self::Files => "Setup.Error.Files",
            Self::Processes => "Setup.Error.Processes",
            Self::RolledBack => "Setup.Error.RolledBack",
            Self::PermissionRefused => "Setup.Error.PermissionRefused",
            Self::StartupUnreadable => "Setup.Error.StartupUnreadable",
            Self::RuntimeRefused => "Setup.Error.RuntimeRefused",
            Self::RuntimeFailed => "Setup.Error.RuntimeFailed",
        }
    }
}

/// The error page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorPage {
    /// The reason.
    pub kind: ErrorKind,
    /// The version of the package (or of this setup when the package cannot be read).
    pub version: String,
    /// The architecture of the package.
    pub architecture: String,
    /// The technical text of the error (the entry of a startup failure, the OS error); it goes into Copy Error Details only.
    pub details: String,
}

/// The key of the line that names `stage`.
#[must_use]
pub const fn stage_key(stage: Stage) -> &'static str {
    match stage {
        Stage::Closing => "Setup.Stage.Closing",
        Stage::Unpacking => "Setup.Stage.Unpacking",
        Stage::Checking => "Setup.Stage.Checking",
        Stage::InstallingRuntime => "Setup.Stage.Runtime",
        Stage::ReplacingClassic => "Setup.Stage.ReplacingClassic",
        Stage::MovingStartup => "Setup.Stage.MovingStartup",
        Stage::Shortcuts => "Setup.Stage.Shortcuts",
        Stage::Finishing => "Setup.Stage.Finishing",
    }
}

/// What a button does: it gets the window, the GPUI window and the context.
type Click = fn(&mut SetupWindow, &mut Window, &mut Context<SetupWindow>);

impl SetupWindow {
    /// The body of the window: the page of the current state.
    pub(super) fn page_body(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.state.clone() {
            State::Start(page) => self.start_page(&page, cx),
            State::Consent(page) => self.consent_page(page, cx),
            State::Progress(page) => self.progress_page(page, cx),
            State::Done(page) => self.done_page(&page, cx),
            State::Error(page) => self.error_page_view(&page, cx),
        }
    }

    /// A footer button; the primary one is `setup-primary`, the others carry their own id.
    fn button(&self, id: &'static str, label: String, look: Look, click: Click, cx: &mut Context<Self>) -> AnyElement {
        let button = Button::new(id).label(label);
        let button = match look {
            Look::Primary => button.primary(),
            Look::Outline => button.outline(),
            Look::Plain => button,
        };
        div()
            .debug_selector(move || id.to_owned())
            .child(button.on_click(cx.listener(move |this, _, window, cx| click(this, window, cx))))
            .into_any_element()
    }

    /// The footer row: a flexible space, then the buttons in reading order, the primary one last.
    fn footer(&self, buttons: Vec<AnyElement>) -> AnyElement {
        row(self.texts.rtl())
            .w_full()
            .flex_none()
            .items_center()
            .gap_2()
            .child(div().flex_1())
            .children(buttons)
            .into_any_element()
    }

    /// The frame of every page: the logo, the title and the body (the content scrolls past 480 px), then the footer.
    fn frame(&self, title: String, content: Vec<AnyElement>, footer: AnyElement, cx: &App) -> AnyElement {
        let rtl = self.texts.rtl();
        let _ = cx;
        v_flex()
            .flex_1()
            .min_h_0()
            .p_6()
            .gap_4()
            .text_start_in(rtl)
            .child(
                row(rtl).w_full().flex_none().child(
                    div()
                        .debug_selector(|| "setup-logo".to_string())
                        .flex_none()
                        .child(img(SharedString::from(LOGO_ASSET)).w(px(48.)).h(px(48.))),
                ),
            )
            .child(
                div().flex_1().min_h_0().overflow_y_scrollbar().child(
                    v_flex()
                        .w_full()
                        .gap_3()
                        .text_start_in(rtl)
                        .child(
                            div()
                                .debug_selector(|| "setup-title".to_string())
                                .text_xl()
                                .font_semibold()
                                .child(title),
                        )
                        .children(content),
                ),
            )
            .child(footer)
            .into_any_element()
    }

    fn body_text(&self, id: &'static str, text: String) -> AnyElement {
        div()
            .debug_selector(move || id.to_owned())
            .text_sm()
            .child(text)
            .into_any_element()
    }

    fn muted_text(&self, id: &'static str, text: String, cx: &App) -> AnyElement {
        div()
            .debug_selector(move || id.to_owned())
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(text)
            .into_any_element()
    }

    fn start_page(&self, page: &StartPage, cx: &mut Context<Self>) -> AnyElement {
        let texts = self.texts;
        let (title, body, primary) = match &page.kind {
            StartKind::Classic { version } => (
                texts.tr("Setup.Start.Classic.Title"),
                texts.tr_with("Setup.Start.Classic.Body", &[("version", version)]),
                texts.tr("Setup.Start.Classic.Primary"),
            ),
            StartKind::Older { old, new } => (
                texts.tr("Setup.Start.Older.Title"),
                texts.tr_with("Setup.Start.Older.Body", &[("old", old), ("new", new)]),
                texts.tr("Setup.Start.Older.Primary"),
            ),
            StartKind::Same { version } => (
                texts.tr("Setup.Start.Same.Title"),
                texts.tr_with("Setup.Start.Same.Body", &[("version", version)]),
                texts.tr("Setup.Start.Same.Primary"),
            ),
        };
        let mut content = vec![self.body_text("setup-body", body)];
        if matches!(page.kind, StartKind::Classic { .. }) {
            content.push(
                div()
                    .debug_selector(|| "setup-notice".to_string())
                    .child(Alert::warning(
                        "setup-classic-notice",
                        texts.tr("Setup.Start.Classic.Notice"),
                    ))
                    .into_any_element(),
            );
        }
        if page.permission_notice {
            content.push(
                div()
                    .debug_selector(|| "setup-permission".to_string())
                    .child(Alert::info(
                        "setup-permission-notice",
                        texts.tr("Setup.Start.Permission"),
                    ))
                    .into_any_element(),
            );
        }
        if page.runtime_notice {
            content.push(
                div()
                    .debug_selector(|| "setup-runtime".to_string())
                    .child(Alert::info(
                        "setup-runtime-notice",
                        texts.tr("Setup.Start.RuntimeNotice"),
                    ))
                    .into_any_element(),
            );
        }
        let footer = self.footer(vec![
            self.button(
                "setup-close",
                texts.tr("Setup.Close"),
                Look::Plain,
                |_, window, _| window.remove_window(),
                cx,
            ),
            self.button(
                "setup-primary",
                primary,
                Look::Primary,
                |this, _, cx| this.continue_from_start(cx),
                cx,
            ),
        ]);
        self.frame(title, content, footer, cx)
    }

    /// One switch row of the data question: the title, the description and the hint, the switch at the end edge.
    fn switch_row(&self, id: &'static str, key: &'static str, switch: Switch, cx: &App) -> AnyElement {
        let texts = self.texts;
        let muted = cx.theme().muted_foreground;
        row(texts.rtl())
            .debug_selector(move || id.to_owned())
            .w_full()
            .gap_4()
            .items_center()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .text_start_in(texts.rtl())
                    .child(div().text_sm().font_semibold().child(texts.tr(key)))
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(texts.tr(&format!("{key}.Description"))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(texts.tr(&format!("{key}.Hint"))),
                    ),
            )
            .child(div().flex_none().child(switch))
            .into_any_element()
    }

    /// The privacy policy section in a scrolling panel, as plain text.
    fn policy_panel(&self, cx: &App) -> AnyElement {
        let lines = self.policy.lines().map(|line| {
            if line.is_empty() {
                div().h(px(6.)).into_any_element()
            } else {
                div().child(line.to_owned()).into_any_element()
            }
        });
        v_flex()
            .w_full()
            .gap_1()
            .child(
                div()
                    .text_sm()
                    .font_semibold()
                    .child(self.texts.tr("Setup.Consent.PolicyTitle")),
            )
            .child(
                div()
                    .debug_selector(|| "setup-policy".to_string())
                    .w_full()
                    .h(px(112.))
                    .rounded(px(8.))
                    .bg(cx.theme().secondary)
                    .p_2()
                    .child(
                        div()
                            .size_full()
                            .overflow_y_scrollbar()
                            .text_xs()
                            .child(v_flex().w_full().text_start_in(self.texts.rtl()).children(lines)),
                    ),
            )
            .into_any_element()
    }

    fn consent_page(&self, page: ConsentPage, cx: &mut Context<Self>) -> AnyElement {
        let texts = self.texts;
        let report = Switch::new("consent-report-switch")
            .checked(page.error_reporting)
            .accessibility_label(texts.tr("Setup.Consent.ReportData"))
            .on_click(cx.listener(|this, value: &bool, _, cx| this.toggle_error_reporting(*value, cx)));
        let statistics = Switch::new("consent-statistics-switch")
            .checked(page.usage_statistics)
            .accessibility_label(texts.tr("Setup.Consent.StatisticsData"))
            .on_click(cx.listener(|this, value: &bool, _, cx| this.toggle_usage_statistics(*value, cx)));
        let content = vec![
            self.body_text("setup-body", texts.tr("Setup.Consent.Body")),
            self.switch_row("consent-report", "Setup.Consent.ReportData", report, cx),
            self.switch_row("consent-statistics", "Setup.Consent.StatisticsData", statistics, cx),
            self.muted_text("setup-search-text", texts.tr("Setup.Consent.SearchText"), cx),
            self.muted_text("setup-note", texts.tr("Setup.Consent.Note"), cx),
            self.policy_panel(cx),
        ];
        let footer = self.footer(vec![
            self.button(
                "setup-close",
                texts.tr("Setup.Close"),
                Look::Plain,
                |_, window, _| window.remove_window(),
                cx,
            ),
            self.button(
                "setup-primary",
                texts.tr("Setup.Consent.Continue"),
                Look::Primary,
                |this, _, cx| this.continue_from_consent(cx),
                cx,
            ),
        ]);
        self.frame(texts.tr("Setup.Consent.Title"), content, footer, cx)
    }

    fn progress_page(&self, page: ProgressPage, cx: &mut Context<Self>) -> AnyElement {
        let texts = self.texts;
        let title = texts.tr(if page.updating {
            "Setup.Progress.Updating"
        } else {
            "Setup.Progress.Installing"
        });
        let line = texts.tr(page.stage.map_or("Setup.Progress.Preparing", stage_key));
        let percent = format!("{}%", page.percent);
        let bar = row(texts.rtl())
            .w_full()
            .gap_3()
            .items_center()
            .child(
                div().flex_1().child(
                    Progress::new("setup-progress")
                        .h(px(8.))
                        .value(f32::from(page.percent))
                        .accessibility_label(line.clone()),
                ),
            )
            .child(
                div()
                    .debug_selector(|| "setup-percent".to_string())
                    .flex_none()
                    .text_xs()
                    .child(percent),
            )
            .into_any_element();
        let content = vec![self.body_text("setup-stage", line), bar];
        let footer = if page.offers_stop() {
            self.footer(vec![self.button(
                "setup-stop",
                texts.tr("Setup.Stop"),
                Look::Outline,
                |this, window, _| this.stop(window),
                cx,
            )])
        } else {
            self.footer(vec![self.muted_text(
                "setup-almost",
                texts.tr("Setup.Progress.AlmostDone"),
                cx,
            )])
        };
        self.frame(title, content, footer, cx)
    }

    fn done_page(&self, page: &DonePage, cx: &mut Context<Self>) -> AnyElement {
        let texts = self.texts;
        let mut content = vec![self.body_text("setup-body", texts.tr("Setup.Done.Body"))];
        if !page.warnings.is_empty() {
            content.push(self.muted_text("setup-warnings", texts.tr("Setup.Done.Warnings"), cx));
        }
        let footer = self.footer(vec![
            self.button(
                "setup-close",
                texts.tr("Setup.Close"),
                Look::Plain,
                |_, window, _| window.remove_window(),
                cx,
            ),
            self.button(
                "setup-primary",
                texts.tr("Setup.Done.Start"),
                Look::Primary,
                |this, window, _| this.start_sucrose(window),
                cx,
            ),
        ]);
        self.frame(texts.tr("Setup.Done.Title"), content, footer, cx)
    }

    fn error_page_view(&self, page: &ErrorPage, cx: &mut Context<Self>) -> AnyElement {
        let texts = self.texts;
        // Only the runtime failure names its reason in its own sentence; the other texts have no placeholder.
        let reason = texts.tr_with(page.kind.key(), &[("reason", &page.details)]);
        let detail = texts.tr_with(
            "Setup.Error.Detail",
            &[
                ("version", &page.version),
                ("architecture", &page.architecture),
                ("reason", &reason),
            ],
        );
        let content = vec![
            self.body_text("setup-body", texts.tr("Setup.Error.Body")),
            self.muted_text("setup-detail", detail, cx),
        ];
        let footer = self.footer(vec![
            self.button(
                "setup-copy",
                texts.tr("Setup.Error.Copy"),
                Look::Outline,
                |this, _, cx| this.copy_error(cx),
                cx,
            ),
            self.button(
                "setup-close",
                texts.tr("Setup.Close"),
                Look::Plain,
                |_, window, _| window.remove_window(),
                cx,
            ),
            self.button(
                "setup-primary",
                texts.tr("Setup.Error.TryAgain"),
                Look::Primary,
                |this, _, cx| this.try_again(cx),
                cx,
            ),
        ]);
        self.frame(texts.tr("Setup.Error.Title"), content, footer, cx)
    }
}

/// How a footer button looks.
#[derive(Clone, Copy)]
enum Look {
    Primary,
    Outline,
    Plain,
}
