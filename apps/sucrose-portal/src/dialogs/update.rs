//! The Update window (SVC-03, UI-04): where an update check, a download, the check of the package and the start of the installer
//! are shown. The service owns the update; this window only draws the `UpdateView` it sends and asks for a check
//! (`CheckForUpdates`) or for the download to stop (`StopUpdate`). The Portal makes no network request itself.
//!
//! One layout, two hosts (maintainer, 2026-12-03): a modal dialog of the open Portal ([`open_modal`]: About's Check for Updates, and
//! the tray item, which brings the Portal forward) and the compact window of `sucrose-portal.exe UpdateWindow` ([`run_window`]), which opens
//! only this window, talks to the service for the update state and nothing else, and ends when the window closes. Opening
//! the release page goes through [`super::open_link`] with an address built here from a checked version, never an asset address (D-11).

use std::{process::ExitCode, time::Duration};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, TitleBar, WindowExt as _,
    button::{Button, ButtonVariants as _},
    progress::Progress,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::language::{Language, Source};
use sucrose_ipc::portal::{PortalEvent, PortalPage, PortalRequest, UpdateFailure, UpdateStage, UpdateView};

use super::{body, footer, open_link, review::size_text, urls};
use crate::{
    i18n::{self, tr, tr_plain, tr_with},
    ipc::{LinkEvent, ServiceLink},
    theme::{self, Mirror as _},
};

/// The width of the window and of the dialog (UI-SPEC "Update window").
pub const WINDOW_WIDTH: f32 = 480.0;
/// The height of the compact window: its text wraps, so the room is generous.
const WINDOW_HEIGHT: f32 = 280.0;
/// How long the compact window waits after the Welcome for a running state the service may send, before it asks for a check.
const RUNNING_STATE_WAIT: Duration = Duration::from_millis(300);

/// A text of the window: the key and the values its placeholders take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// The key of the text.
    pub key: &'static str,
    /// The placeholder names and their values.
    pub values: Vec<(&'static str, String)>,
}

impl Line {
    fn new(key: &'static str) -> Self {
        Self {
            key,
            values: Vec::new(),
        }
    }

    fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.values.push((name, value.into()));
        self
    }

    /// The text in the current language.
    #[must_use]
    pub fn text(&self) -> SharedString {
        if self.values.is_empty() {
            tr(self.key)
        } else {
            let values: Vec<(&str, &str)> = self
                .values
                .iter()
                .map(|(name, value)| (*name, value.as_str()))
                .collect();
            tr_with(self.key, &values)
        }
    }
}

/// The picture of a state (UI-SPEC: RefreshCw while working, CircleCheck, Download, ShieldCheck, CircleAlert).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    /// Checking or starting the installer.
    Working,
    /// Up to date.
    Success,
    /// Downloading.
    Downloading,
    /// The package is being checked.
    Verifying,
    /// A failure.
    Error,
}

impl Glyph {
    const fn icon(self) -> IconName {
        match self {
            Self::Working => IconName::RefreshCw,
            Self::Success => IconName::CircleCheck,
            Self::Downloading => IconName::Download,
            Self::Verifying => IconName::ShieldCheck,
            Self::Error => IconName::CircleAlert,
        }
    }
}

/// A button of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Stop Download: asks the service to stop; the window then shows the Stopped state.
    StopDownload,
    /// Try Again: asks for a whole new check.
    TryAgain,
    /// Open Release Page: opens the page of the release in the browser.
    OpenReleasePage,
    /// Close.
    Close,
}

impl Action {
    /// The element id and the text key of the button.
    const fn parts(self) -> (&'static str, &'static str) {
        match self {
            Self::StopDownload => ("update-stop", "Portal.Update.StopDownload"),
            Self::TryAgain => ("update-retry", "Portal.Update.TryAgain"),
            Self::OpenReleasePage => ("update-release", "Portal.Update.OpenReleasePage"),
            Self::Close => ("update-close", "Portal.Update.Close"),
        }
    }
}

/// What the window shows in one state.
#[derive(Debug, Clone, PartialEq)]
pub struct DialogState {
    /// The picture.
    pub glyph: Glyph,
    /// Whether the picture is drawn in the destructive color.
    pub danger: bool,
    /// The Heading.
    pub heading: Line,
    /// The Label line under the Heading or under the bar.
    pub line: Option<Line>,
    /// The progress bar: `Some(percent)` while downloading, `Some(None)` when the size is not known (an indeterminate bar).
    pub bar: Option<Option<f32>>,
    /// The buttons, left to right in a left-to-right language (the primary one last).
    pub actions: &'static [Action],
    /// Whether Escape closes the window.
    pub escape_closes: bool,
}

/// The key of the text of a failure.
const fn failure_key(failure: UpdateFailure) -> &'static str {
    match failure {
        UpdateFailure::NoConnection => "Portal.Update.Error.NoConnection",
        UpdateFailure::ReleasesUnreadable => "Portal.Update.Error.ReleasesUnreadable",
        UpdateFailure::NoInstallerForArch => "Portal.Update.Error.NoInstallerForArch",
        UpdateFailure::DownloadFailed => "Portal.Update.Error.DownloadFailed",
        UpdateFailure::Stopped => "Portal.Update.Error.Stopped",
        UpdateFailure::VerificationFailed => "Portal.Update.Error.VerificationFailed",
        UpdateFailure::InstallerNotStarted => "Portal.Update.Error.InstallerNotStarted",
        UpdateFailure::TemporaryFolder => "Portal.Update.Error.TemporaryFolder",
    }
}

/// The name of this build's architecture as the release packages spell it.
const fn architecture() -> &'static str {
    if cfg!(target_arch = "x86_64") {
        "x64"
    } else if cfg!(target_arch = "aarch64") {
        "ARM64"
    } else if cfg!(target_arch = "x86") {
        "x86"
    } else {
        std::env::consts::ARCH
    }
}

/// How far a download is, in percent; `None` while the total is unknown.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a progress bar needs no more precision than f32 gives"
)]
fn percent(done: u64, total: u64) -> Option<f32> {
    (total > 0).then(|| (done.min(total) as f64 / total as f64 * 100.0).floor() as f32)
}

/// What the window shows for `view`; `architecture` names this computer in the "no installer" text.
#[must_use]
pub fn dialog_state(view: &UpdateView, architecture: &str) -> DialogState {
    let version = view.version.clone().unwrap_or_default();
    match view.stage {
        UpdateStage::Checking => DialogState {
            glyph: Glyph::Working,
            danger: false,
            heading: Line::new("Portal.Update.Checking"),
            line: None,
            bar: None,
            actions: &[],
            escape_closes: true,
        },
        UpdateStage::UpToDate => DialogState {
            glyph: Glyph::Success,
            danger: false,
            heading: Line::new("Portal.Update.UpToDate").with("version", version),
            line: None,
            bar: None,
            actions: &[Action::Close],
            escape_closes: true,
        },
        // Found is the moment before the download starts: it reads as the start of the download.
        UpdateStage::Found | UpdateStage::Downloading => {
            let shown = percent(view.done, view.total);
            DialogState {
                glyph: Glyph::Downloading,
                danger: false,
                heading: Line::new("Portal.Update.Downloading").with("version", version),
                line: shown.map(|shown| {
                    Line::new("Portal.Update.Progress")
                        .with("percent", format!("{shown:.0}%"))
                        .with("done", size_text(view.done))
                        .with("total", size_text(view.total))
                }),
                bar: Some(shown),
                actions: &[Action::StopDownload],
                escape_closes: false,
            }
        }
        UpdateStage::Verifying => DialogState {
            glyph: Glyph::Verifying,
            danger: false,
            heading: Line::new("Portal.Update.Verifying"),
            line: None,
            bar: None,
            actions: &[],
            escape_closes: false,
        },
        UpdateStage::Installing => DialogState {
            glyph: Glyph::Working,
            danger: false,
            heading: Line::new("Portal.Update.Installing"),
            line: None,
            bar: None,
            actions: &[],
            escape_closes: false,
        },
        UpdateStage::Failed => {
            let failure = view.failure.unwrap_or(UpdateFailure::DownloadFailed);
            DialogState {
                glyph: Glyph::Error,
                danger: true,
                heading: Line::new(failure_key(failure)).with("architecture", architecture),
                line: None,
                bar: None,
                actions: &[Action::Close, Action::OpenReleasePage, Action::TryAgain],
                escape_closes: true,
            }
        }
    }
}

/// Whether a check or an update is under way in `stage`.
const fn is_running(stage: UpdateStage) -> bool {
    matches!(
        stage,
        UpdateStage::Checking
            | UpdateStage::Found
            | UpdateStage::Downloading
            | UpdateStage::Verifying
            | UpdateStage::Installing
    )
}

/// Whether `stage` is about the release that was found (not the running version).
const fn is_about_release(stage: UpdateStage) -> bool {
    matches!(
        stage,
        UpdateStage::Found | UpdateStage::Downloading | UpdateStage::Verifying | UpdateStage::Installing
    )
}

/// The state a window starts from: the running one the service told, else Checking (a finished state of an earlier check is
/// not shown again; the check the window asks for answers anew).
#[must_use]
pub fn initial_view(latest: Option<&UpdateView>) -> UpdateView {
    match latest {
        Some(view) if is_running(view.stage) => view.clone(),
        _ => UpdateView {
            stage: UpdateStage::Checking,
            version: None,
            done: 0,
            total: 0,
            failure: None,
            manual: true,
        },
    }
}

/// Whether `version` is four or fewer dot-separated numbers, the only text that goes into a release address.
fn is_release_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 32
        && version
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

/// The address Open Release Page opens: the page of `version`'s tag, or the list of releases when no version is known. Never the
/// address of a file of the release (D-11, T-05-170).
#[must_use]
pub fn release_page(version: Option<&str>) -> String {
    match version.filter(|version| is_release_version(version)) {
        Some(version) => format!("{}/v{version}", urls::RELEASE_TAG),
        None => urls::RELEASES.to_owned(),
    }
}

/// Where the window is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    /// The compact window of `UpdateWindow`.
    Window,
    /// A dialog of the open Portal.
    Modal,
}

/// The Update window: the latest state of the check and what the buttons do.
pub struct UpdateDialog {
    view: UpdateView,
    /// The release the person was told about last: Open Release Page opens its page.
    release: Option<String>,
    link: ServiceLink,
    host: Host,
    /// The compact window has not yet asked for a check: until it has, only a running state of the service is shown, so a state of an
    /// earlier check never shows. It stops waiting when it asks, or when the service says with a Focus on the Update page that it
    /// started the window for its own check (a finished state is then shown, see `kept`).
    awaiting: bool,
    /// The latest finished state that arrived while the window waits: shown only if the service says it started this window for its
    /// own check, so a window started by hand never shows a state of an earlier check.
    kept: Option<UpdateView>,
    focus: FocusHandle,
}

impl UpdateDialog {
    /// A window that starts on `view`.
    pub fn new(view: UpdateView, link: ServiceLink, host: Host, cx: &mut Context<Self>) -> Self {
        let mut dialog = Self {
            view: view.clone(),
            release: None,
            link,
            host,
            awaiting: host == Host::Window,
            kept: None,
            focus: cx.focus_handle(),
        };
        dialog.note(&view);
        dialog
    }

    /// The state shown now.
    #[cfg(test)]
    #[must_use]
    pub fn view(&self) -> &UpdateView {
        &self.view
    }

    fn state(&self) -> DialogState {
        dialog_state(&self.view, architecture())
    }

    /// Writes the line the checks read, and keeps the release a state names.
    fn note(&mut self, view: &UpdateView) {
        if let Some(failure) = view.failure {
            tracing::info!(state = ?view.stage, failure = ?failure, "update dialog");
        } else {
            tracing::info!(state = ?view.stage, "update dialog");
        }
        if is_about_release(view.stage)
            && let Some(version) = &view.version
        {
            self.release = Some(version.clone());
        }
    }

    /// The service reported a state.
    pub fn set_view(&mut self, view: UpdateView, cx: &mut Context<Self>) {
        if self.awaiting {
            if !is_running(view.stage) {
                self.kept = Some(view);
                return;
            }
            // A check is already under way: the window shows it and asks for nothing.
            self.awaiting = false;
            self.kept = None;
        }
        self.note(&view);
        self.view = view;
        cx.notify();
    }

    /// The service said with a Focus on the Update page that it started this window for its own check: the window shows that check, its
    /// end included, and asks for none (one action, one request: 261216-mot).
    fn shown_for_service_check(&mut self, cx: &mut Context<Self>) {
        if !self.awaiting {
            return;
        }
        self.awaiting = false;
        if let Some(view) = self.kept.take() {
            self.note(&view);
            self.view = view;
            cx.notify();
        }
    }

    /// The compact window's first decision, a moment after the Welcome: ask for a check unless the service already showed a running
    /// state or said it started this window for its own check.
    pub fn check_unless_running(&mut self, cx: &mut Context<Self>) {
        if !self.awaiting {
            return;
        }
        self.awaiting = false;
        self.kept = None;
        self.link.send(PortalRequest::CheckForUpdates);
        let view = initial_view(None);
        self.note(&view);
        self.view = view;
        cx.notify();
    }

    /// What a button does. Close leaves the window; the others only talk to the service or the browser.
    pub fn press(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::StopDownload => self.link.send(PortalRequest::StopUpdate),
            Action::TryAgain => {
                self.awaiting = false;
                self.kept = None;
                self.link.send(PortalRequest::CheckForUpdates);
                let view = initial_view(None);
                self.note(&view);
                self.view = view;
                cx.notify();
            }
            Action::OpenReleasePage => open_link(&release_page(self.release.as_deref()), cx),
            Action::Close => self.close(window, cx),
        }
    }

    /// The window is about to close: a download in progress stops with it. Always lets it close.
    pub fn close_requested(&mut self) -> bool {
        if matches!(self.view.stage, UpdateStage::Found | UpdateStage::Downloading) {
            self.link.send(PortalRequest::StopUpdate);
        }
        true
    }

    /// Closes the window or the dialog, after stopping a download that runs.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_requested();
        match self.host {
            Host::Window => window.remove_window(),
            Host::Modal => {
                cx.set_global(Open(None));
                window.close_dialog(cx);
            }
        }
    }

    /// Escape: closes the window only in the states that allow it. Returns whether it did.
    pub fn on_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.state().escape_closes {
            self.close(window, cx);
            true
        } else {
            false
        }
    }

    /// What the compact window does with an event of the link.
    pub fn on_link_event(&mut self, event: LinkEvent, cx: &mut Context<Self>) {
        match event {
            LinkEvent::Event(PortalEvent::UpdateState(view)) => self.set_view(view, cx),
            LinkEvent::Event(PortalEvent::Welcome { .. }) => {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(RUNNING_STATE_WAIT).await;
                    this.update(cx, |dialog, cx| dialog.check_unless_running(cx)).ok();
                })
                .detach();
            }
            LinkEvent::Event(PortalEvent::Focus {
                page: Some(PortalPage::Update),
            }) => {
                self.shown_for_service_check(cx);
                cx.activate(true);
            }
            LinkEvent::Event(PortalEvent::Focus { .. }) => cx.activate(true),
            // The service stops (Close Applications, or the setup asked Sucrose to close for an update): the window goes with it. The
            // line says it was heard; the service waits for this process to end, and ends it after its close grace.
            LinkEvent::Event(PortalEvent::Close) => {
                tracing::info!("the service is stopping, closing the Update window");
                cx.quit();
            }
            // Another Portal is open, or the service refuses this one: there is nothing left to show.
            LinkEvent::Event(PortalEvent::AlreadyOpen { .. } | PortalEvent::Refused { .. }) => {
                cx.quit();
            }
            LinkEvent::Failed => {
                self.awaiting = false;
                self.kept = None;
                let view = UpdateView {
                    stage: UpdateStage::Failed,
                    version: None,
                    done: 0,
                    total: 0,
                    failure: Some(UpdateFailure::NoConnection),
                    manual: true,
                };
                self.note(&view);
                self.view = view;
                cx.notify();
            }
            LinkEvent::Connecting | LinkEvent::Connected | LinkEvent::Lost { .. } | LinkEvent::Event(_) => {}
        }
    }

    /// The part both hosts draw: the picture and the Heading, the bar and its line.
    fn content(&self, state: &DialogState, cx: &App) -> Div {
        let theme = cx.theme();
        let mut icon = Icon::new(state.glyph.icon()).with_size(px(24.));
        if state.danger {
            icon = icon.text_color(theme.danger);
        }
        let heading = theme::row()
            .gap_3()
            .items_center()
            .child(
                div()
                    .debug_selector(|| "update-icon".to_string())
                    .flex_none()
                    .child(icon),
            )
            .child(
                div()
                    .debug_selector(|| "update-heading".to_string())
                    .flex_1()
                    .min_w_0()
                    .text_base()
                    .font_semibold()
                    .child(state.heading.text()),
            );
        v_flex()
            .w_full()
            .gap_4()
            .text_start()
            .child(heading)
            .when_some(state.bar, |column, shown| {
                column.child(
                    Progress::new("update-progress")
                        .h(px(8.))
                        .loading(shown.is_none())
                        .value(shown.unwrap_or(0.))
                        .accessibility_label(state.heading.text()),
                )
            })
            .when_some(state.line.as_ref(), |column, line| {
                column.child(
                    div()
                        .debug_selector(|| "update-line".to_string())
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(line.text()),
                )
            })
    }
}

/// The button of `action` for the dialog `dialog`.
fn action_button(dialog: &Entity<UpdateDialog>, action: Action) -> AnyElement {
    let (id, key) = action.parts();
    let button = Button::new(id).label(tr(key));
    let button = if action == Action::TryAgain {
        button.primary()
    } else {
        button.outline()
    };
    let dialog = dialog.clone();
    div()
        .debug_selector(move || id.to_string())
        .child(button.on_click(move |_, window, cx| {
            dialog.update(cx, |dialog, cx| dialog.press(action, window, cx));
        }))
        .into_any_element()
}

impl Render for UpdateDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state();
        let content = self.content(&state, cx);
        if self.host == Host::Modal {
            // The dialog draws the title, the footer and the way out around this.
            return content.into_any_element();
        }
        let this = cx.entity();
        let theme = cx.theme();
        let mut buttons = footer().w_full();
        for action in state.actions {
            buttons = buttons.child(action_button(&this, *action));
        }
        v_flex()
            .id("update-window")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .key_context("UpdateWindow")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.on_escape(window, cx);
                }
            }))
            .child(window_title_bar(&this))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .p_6()
                    .gap_4()
                    .child(content)
                    .child(div().flex_1())
                    .child(buttons),
            )
            .into_any_element()
    }
}

/// The title bar of the compact window: the title, then Minimize and Close, no Maximize (the window is not resizable), as the legacy
/// Update window (MainWindow.xaml: ResizeMode NoResize, ShowMaximize False, ShowMinimize True; G-05-12). The component's own window
/// controls are off. Where the OS draws the window buttons itself (`system_window_buttons`, the macOS traffic lights) none are
/// drawn here. Close goes through [`UpdateDialog::close`], the path of the OS close, so a download in progress stops with it.
/// In a right-to-left layout the buttons sit at the left edge with Close outermost: the row is reversed and the component's
/// left padding, which keeps the end controls away from the edge on Linux, is dropped.
fn window_title_bar(dialog: &Entity<UpdateDialog>) -> TitleBar {
    let bar = theme::title_bar().window_controls(false);
    let mut row = theme::row()
        .w_full()
        .h_full()
        .items_center()
        .child(theme::title_text(tr("Update.WindowTitle")));
    if sucrose_platform::current().capabilities().system_window_buttons {
        return bar.child(row);
    }
    let bar = if theme::direction().is_rtl() {
        // The component's left padding would keep the buttons off the left edge on Linux.
        bar.pl(px(0.)) // rtl: physical
    } else {
        bar
    };
    let dialog = dialog.clone();
    row = row
        .child(theme::title_button(
            theme::TitleButton::Minimize,
            "update-title-minimize",
            |window, _| window.minimize_window(),
        ))
        .child(theme::title_button(
            theme::TitleButton::Close,
            "update-title-close",
            move |window, cx| dialog.update(cx, |dialog, cx| dialog.close(window, cx)),
        ));
    bar.child(row)
}

/// The modal dialog that is open, if any; the Portal's event handler routes the service's states to it.
#[derive(Default)]
struct Open(Option<Entity<UpdateDialog>>);

impl Global for Open {}

/// The latest state the service sent, so a dialog opened during a check shows it.
#[derive(Default)]
struct Latest(Option<UpdateView>);

impl Global for Latest {}

/// Opens the Update window as a dialog of the Portal window. It starts on the running state the service told, else on Checking
/// (About's click asks for a check at the same time; for the service's Focus the state of the service's check follows, or a launcher's
/// Focus asks). Escape and a click outside close it only where the state allows.
pub fn open_modal(link: ServiceLink, window: &mut Window, cx: &mut App) {
    let latest = cx.try_global::<Latest>().and_then(|latest| latest.0.clone());
    let view = initial_view(latest.as_ref());
    let dialog = cx.new(|cx| UpdateDialog::new(view, link, Host::Modal, cx));
    cx.set_global(Open(Some(dialog.clone())));
    window.open_dialog(cx, move |shell, window, cx| {
        let state = dialog.read(cx).state();
        let mut buttons = footer();
        for action in state.actions {
            buttons = buttons.child(action_button(&dialog, *action));
        }
        let mut shell = shell
            .title(tr("Update.WindowTitle"))
            .w(px(WINDOW_WIDTH))
            .keyboard(state.escape_closes)
            .overlay_closable(state.escape_closes)
            .close_button(state.escape_closes)
            .child(body(window, [dialog.clone().into_any_element()]));
        if !state.actions.is_empty() {
            shell = shell.footer(buttons);
        }
        shell
    });
}

/// When updates were last checked, as text: what the settings kept (`Update.Time`) until a check of this run stamps it.
#[derive(Default)]
struct Checked(String);

impl Global for Checked {}

/// Keeps the stored `Update.Time` the service reported (a Welcome or a new view of the settings).
pub fn remember_time(text: &str, cx: &mut App) {
    cx.set_global(Checked(text.to_owned()));
}

/// The text of the last check's time, when the Portal knows one: the stored text or the stamp of a check of this run. About formats it.
#[must_use]
pub fn last_checked(cx: &App) -> Option<String> {
    cx.try_global::<Checked>().map(|checked| checked.0.clone())
}

/// Whether the latest state the service sent since the Welcome is a running one: a check of the service is under way.
#[must_use]
pub fn service_check_runs(cx: &App) -> bool {
    cx.try_global::<Latest>()
        .and_then(|latest| latest.0.as_ref())
        .is_some_and(|view| is_running(view.stage))
}

/// Forgets the kept state: one of an earlier service connection is not the current one (the service sends the current one right after
/// its Welcome).
pub fn forget_state(cx: &mut App) {
    cx.set_global(Latest(None));
}

/// The service reported a state: it is kept for a window opened later, and an open dialog shows it.
pub fn on_state(view: UpdateView, window: &mut Window, cx: &mut App) {
    // A check starts: the service saves the time it began (Update.Time); About shows it without asking for the settings again.
    if view.stage == UpdateStage::Checking
        && let Some(now) = sucrose_platform::local_date_time(std::time::SystemTime::now())
    {
        remember_time(&now, cx);
    }
    cx.set_global(Latest(Some(view.clone())));
    if let Some(dialog) = cx.try_global::<Open>().and_then(|open| open.0.clone()) {
        dialog.update(cx, |dialog, cx| dialog.set_view(view, cx));
        window.refresh();
    }
}

/// The options of the compact window: 480 px wide, minimizable but neither resizable nor maximizable (Minimize and Close in its bar, as
/// the legacy window: MainWindow.xaml 21 and 54-55), centred, without focus when an automated check asks.
fn window_options(no_focus: bool, cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: None,
        is_resizable: false,
        is_minimizable: true,
        focus: !no_focus,
        titlebar: Some(TitlebarOptions {
            title: Some(tr_plain("Update.WindowTitle").into()),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}

/// The compact mode: opens the Update window alone, shows what the service reports and ends when the window closes. `early` are the
/// events that were ready before the window opened (the Welcome among them); `events` are the later ones.
pub fn run_window(
    no_focus: bool,
    link: ServiceLink,
    early: Vec<LinkEvent>,
    events: async_channel::Receiver<LinkEvent>,
    settings: Option<(Option<String>, sucrose_core::settings::ThemeMode)>,
) -> ExitCode {
    let (stored, mode) = settings.unwrap_or((None, sucrose_core::settings::ThemeMode::System));
    let (language, source): (Language, Source) =
        i18n::start_language(stored.as_deref(), sucrose_platform::current().os_ui_language());
    gpui_kit::application()
        .with_assets(crate::assets::PortalAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            i18n::apply_language(language, source, cx);
            theme::install(cx);
            theme::apply_initial(mode, cx);
            // The window is the whole process: when it closes, the process ends.
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            let options = window_options(no_focus, cx);
            let opened = gpui_kit::open_window(options, cx, move |window, cx| {
                let dialog = cx.new(|cx| UpdateDialog::new(initial_view(None), link, Host::Window, cx));
                let weak = dialog.downgrade();
                window.on_window_should_close(cx, move |_, cx| {
                    weak.update(cx, |dialog, _| dialog.close_requested()).unwrap_or(true)
                });
                dialog
            });
            cx.spawn(async move |cx| match opened.await {
                Ok((handle, dialog)) => {
                    cx.update(|cx| {
                        crate::log_adapter(handle, "Update window opened", cx);
                        if !no_focus {
                            cx.activate(true);
                        }
                    });
                    for event in early {
                        cx.update(|cx| dialog.update(cx, |dialog, cx| dialog.on_link_event(event, cx)));
                    }
                    while let Ok(event) = events.recv().await {
                        cx.update(|cx| dialog.update(cx, |dialog, cx| dialog.on_link_event(event, cx)));
                    }
                }
                Err(error) => {
                    tracing::error!(error = %crate::error_chain(&error), "cannot open the Update window");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    // GPUI's loop has returned: what is left is the end of the process. With the line of the Close above it shows where a window that
    // outlived its service stopped (debug session update-window-outlives-close).
    tracing::info!("the Update window ended");
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use crossbeam_channel::Receiver;
    // Not `use super::*`: the module's glob import of GPUI brings its `test` macro, which would shadow the built-in attribute.
    use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
    use sucrose_core::language::{Language, Source};
    use sucrose_ipc::portal::{PortalEvent, PortalPage, PortalRequest, UpdateFailure, UpdateStage, UpdateView};

    use super::{
        Action, DialogState, Host, UpdateDialog, WINDOW_HEIGHT, WINDOW_WIDTH, dialog_state, initial_view, release_page,
    };
    use crate::{
        i18n,
        ipc::{LinkEvent, ServiceLink},
    };

    fn view(
        stage: UpdateStage,
        version: Option<&str>,
        done: u64,
        total: u64,
        failure: Option<UpdateFailure>,
    ) -> UpdateView {
        UpdateView {
            stage,
            version: version.map(str::to_owned),
            done,
            total,
            failure,
            manual: true,
        }
    }

    fn failed(failure: UpdateFailure) -> UpdateView {
        view(UpdateStage::Failed, None, 0, 0, Some(failure))
    }

    fn apply(code: &str, cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            let language = Language::from_code(code).expect("one of the 25 languages");
            i18n::apply_language(language, Source::Settings, cx);
        });
    }

    /// The compact window drawn in the language of `code` on `view`, with the requests it sends.
    fn drawn<'a>(
        code: &str,
        view: UpdateView,
        cx: &'a mut TestAppContext,
    ) -> (Entity<UpdateDialog>, &'a mut VisualTestContext, Receiver<PortalRequest>) {
        apply(code, cx);
        let (link, requests) = ServiceLink::recording();
        let (dialog, window) = cx.add_window_view(move |_, cx| UpdateDialog::new(view, link, Host::Window, cx));
        window.simulate_resize(size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)));
        redraw(window);
        (dialog, window, requests)
    }

    fn redraw(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
    }

    fn sent(requests: &Receiver<PortalRequest>) -> Vec<PortalRequest> {
        requests.try_iter().collect()
    }

    fn state_of(view: &UpdateView) -> DialogState {
        dialog_state(view, "x64")
    }

    #[gpui_kit::test]
    fn update_dialog_shows_each_state_with_its_buttons(cx: &mut TestAppContext) {
        let states = [
            (view(UpdateStage::Checking, None, 0, 0, None), vec![], true),
            (
                view(UpdateStage::UpToDate, Some("26.12.2.1"), 0, 0, None),
                vec!["update-close"],
                true,
            ),
            (
                view(UpdateStage::Downloading, Some("26.12.3.1"), 50, 100, None),
                vec!["update-stop"],
                false,
            ),
            (
                view(UpdateStage::Verifying, Some("26.12.3.1"), 0, 0, None),
                vec![],
                false,
            ),
            (
                view(UpdateStage::Installing, Some("26.12.3.1"), 0, 0, None),
                vec![],
                false,
            ),
            (
                failed(UpdateFailure::NoConnection),
                vec!["update-close", "update-release", "update-retry"],
                true,
            ),
        ];
        let every = ["update-close", "update-stop", "update-release", "update-retry"];
        for (shown, buttons, escape) in states {
            let (_dialog, window, _requests) = drawn("EN", shown.clone(), cx);
            for id in every {
                assert_eq!(
                    window.debug_bounds(id).is_some(),
                    buttons.contains(&id),
                    "{:?}: the button {id}",
                    shown.stage
                );
            }
            assert!(window.debug_bounds("update-icon").is_some(), "{:?}", shown.stage);
            assert_eq!(state_of(&shown).escape_closes, escape, "{:?}", shown.stage);
        }
        // The bar and its line show only while downloading, with the percent and the sizes.
        let (_dialog, window, _requests) = drawn(
            "EN",
            view(UpdateStage::Downloading, Some("26.12.3.1"), 512, 2048, None),
            cx,
        );
        assert!(window.debug_bounds("update-line").is_some());
        let downloading = state_of(&view(UpdateStage::Downloading, Some("26.12.3.1"), 512, 2048, None));
        assert_eq!(downloading.heading.text().as_ref(), "Downloading Sucrose 26.12.3.1…");
        assert_eq!(
            downloading.line.expect("a line").text().as_ref(),
            "25% · 512 B of 2.0 KB"
        );
        assert_eq!(downloading.bar, Some(Some(25.0)));
        // A size that is not known gives an indeterminate bar and no line.
        let unknown = state_of(&view(UpdateStage::Downloading, Some("26.12.3.1"), 10, 0, None));
        assert_eq!(unknown.bar, Some(None));
        assert!(unknown.line.is_none());
        // Found reads as the start of the download.
        assert_eq!(
            state_of(&view(UpdateStage::Found, Some("26.12.3.1"), 0, 0, None)).actions,
            [Action::StopDownload]
        );
        let (_dialog, window, _requests) = drawn("EN", view(UpdateStage::Checking, None, 0, 0, None), cx);
        assert!(window.debug_bounds("update-progress").is_none() && window.debug_bounds("update-line").is_none());
        let done = state_of(&view(UpdateStage::UpToDate, Some("26.12.2.1"), 0, 0, None));
        assert_eq!(
            done.heading.text().as_ref(),
            "Sucrose is up to date. Version 26.12.2.1."
        );
        assert_eq!(
            state_of(&view(UpdateStage::Checking, None, 0, 0, None))
                .heading
                .text()
                .as_ref(),
            "Checking for updates…"
        );
        assert_eq!(
            state_of(&view(UpdateStage::Verifying, None, 0, 0, None))
                .heading
                .text()
                .as_ref(),
            "Checking the update's signature…"
        );
        assert_eq!(
            state_of(&view(UpdateStage::Installing, None, 0, 0, None))
                .heading
                .text()
                .as_ref(),
            "Starting the installer. Sucrose will close and open again."
        );
    }

    #[test]
    fn update_dialog_error_texts_follow_the_failure() {
        i18n::test_log::set_locale("en");
        for (failure, text) in [
            (
                UpdateFailure::NoConnection,
                "Sucrose can't reach the update server. Check your connection and try again.",
            ),
            (
                UpdateFailure::ReleasesUnreadable,
                "The list of releases couldn't be read. Try again later.",
            ),
            (
                UpdateFailure::NoInstallerForArch,
                "This release has no installer for your computer (ARM64). Open the release page to download one yourself.",
            ),
            (
                UpdateFailure::DownloadFailed,
                "The update couldn't be downloaded. Check your connection and try again.",
            ),
            (UpdateFailure::Stopped, "The download was stopped."),
            (
                UpdateFailure::VerificationFailed,
                "The update didn't pass Sucrose's security check, so it was deleted and not run. Try again, or download it from the release page.",
            ),
            (
                UpdateFailure::InstallerNotStarted,
                "The installer couldn't be started. Nothing was changed.",
            ),
            (
                UpdateFailure::TemporaryFolder,
                "Sucrose couldn't prepare a folder for the update. Free some disk space and try again.",
            ),
        ] {
            let state = dialog_state(&failed(failure), "ARM64");
            assert_eq!(state.heading.text().as_ref(), text, "{failure:?}");
            assert!(state.danger, "{failure:?}");
            assert_eq!(
                state.actions,
                [Action::Close, Action::OpenReleasePage, Action::TryAgain],
                "{failure:?}"
            );
        }
    }

    #[gpui_kit::test]
    fn update_dialog_try_again_sends_check_and_stop_sends_stop(cx: &mut TestAppContext) {
        let (dialog, window, requests) = drawn("EN", failed(UpdateFailure::DownloadFailed), cx);
        let at = window.debug_bounds("update-retry").expect("Try Again").center();
        window.simulate_click(at, Modifiers::none());
        redraw(window);
        assert_eq!(sent(&requests), [PortalRequest::CheckForUpdates]);
        assert_eq!(
            dialog.read_with(window, |dialog, _| dialog.view().stage),
            UpdateStage::Checking,
            "the window shows the new check at once"
        );

        // The service says the download runs; Stop Download asks it to stop and the window waits for its answer.
        dialog.update(window, |dialog, cx| {
            dialog.set_view(view(UpdateStage::Downloading, Some("26.12.3.1"), 1, 10, None), cx);
        });
        redraw(window);
        let at = window.debug_bounds("update-stop").expect("Stop Download").center();
        window.simulate_click(at, Modifiers::none());
        redraw(window);
        assert_eq!(sent(&requests), [PortalRequest::StopUpdate]);
        dialog.update(window, |dialog, cx| dialog.set_view(failed(UpdateFailure::Stopped), cx));
        redraw(window);
        assert!(
            window.debug_bounds("update-retry").is_some(),
            "the Stopped state offers Try Again"
        );
    }

    #[test]
    fn update_dialog_release_page_is_the_tag_page_of_a_checked_version() {
        assert_eq!(
            release_page(Some("26.12.3.1")),
            "https://github.com/Taiizor/Sucrose/releases/tag/v26.12.3.1"
        );
        for unknown in [
            None,
            Some(""),
            Some("26.12.3.1/../x"),
            Some("v1"),
            Some("1.2.3.4?x=1"),
            Some("a.b"),
        ] {
            assert_eq!(
                release_page(unknown),
                "https://github.com/Taiizor/Sucrose/releases",
                "{unknown:?}"
            );
        }
    }

    #[gpui_kit::test]
    fn update_dialog_open_release_page_opens_the_tag_page_never_an_asset(cx: &mut TestAppContext) {
        let (dialog, window, requests) =
            drawn("EN", view(UpdateStage::Downloading, Some("26.12.3.1"), 1, 10, None), cx);
        // The release the person was told about is the one whose page opens, also after the failure that carries no version.
        dialog.update(window, |dialog, cx| {
            dialog.set_view(view(UpdateStage::Downloading, Some("26.12.3.1"), 2, 10, None), cx);
            dialog.set_view(failed(UpdateFailure::VerificationFailed), cx);
        });
        redraw(window);
        let at = window
            .debug_bounds("update-release")
            .expect("Open Release Page")
            .center();
        window.simulate_click(at, Modifiers::none());
        redraw(window);
        let opened = cx.opened_url().expect("a page was opened");
        assert_eq!(opened, "https://github.com/Taiizor/Sucrose/releases/tag/v26.12.3.1");
        for asset in ["/download/", ".exe", ".7z", ".sig", ".zip"] {
            assert!(!opened.contains(asset), "{opened} is an asset address");
        }
        assert!(
            sent(&requests).is_empty(),
            "opening the page asks the service for nothing"
        );

        // A window that never heard of a release opens the list of releases.
        let (_dialog, window, _requests) = drawn("EN", failed(UpdateFailure::NoConnection), cx);
        let at = window
            .debug_bounds("update-release")
            .expect("Open Release Page")
            .center();
        window.simulate_click(at, Modifiers::none());
        redraw(window);
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://github.com/Taiizor/Sucrose/releases")
        );
    }

    #[gpui_kit::test]
    fn update_dialog_closing_while_downloading_stops_the_download(cx: &mut TestAppContext) {
        let (dialog, window, requests) =
            drawn("EN", view(UpdateStage::Downloading, Some("26.12.3.1"), 1, 10, None), cx);
        assert!(dialog.update(window, |dialog, _| dialog.close_requested()));
        assert_eq!(sent(&requests), [PortalRequest::StopUpdate]);
        // Any other state closes without asking the service for anything.
        for shown in [
            view(UpdateStage::UpToDate, Some("26.12.2.1"), 0, 0, None),
            failed(UpdateFailure::NoConnection),
            view(UpdateStage::Verifying, Some("26.12.3.1"), 0, 0, None),
        ] {
            let (dialog, window, requests) = drawn("EN", shown.clone(), cx);
            assert!(dialog.update(window, |dialog, _| dialog.close_requested()));
            assert!(sent(&requests).is_empty(), "{:?}", shown.stage);
        }
    }

    #[gpui_kit::test]
    fn update_dialog_ignores_escape_while_verifying_or_installing(cx: &mut TestAppContext) {
        for stage in [
            UpdateStage::Verifying,
            UpdateStage::Installing,
            UpdateStage::Downloading,
        ] {
            let (dialog, window, requests) = drawn("EN", view(stage, Some("26.12.3.1"), 1, 10, None), cx);
            assert!(!state_of(&view(stage, None, 0, 0, None)).escape_closes, "{stage:?}");
            let closed = dialog.update_in(window, |dialog, window, cx| dialog.on_escape(window, cx));
            assert!(!closed, "{stage:?}: Escape is ignored");
            assert!(sent(&requests).is_empty(), "{stage:?}");
        }
        for shown in [
            view(UpdateStage::UpToDate, Some("26.12.2.1"), 0, 0, None),
            failed(UpdateFailure::Stopped),
        ] {
            let (dialog, window, _requests) = drawn("EN", shown.clone(), cx);
            let closed = dialog.update_in(window, |dialog, window, cx| dialog.on_escape(window, cx));
            assert!(closed, "{:?}: Escape closes", shown.stage);
        }
    }

    #[gpui_kit::test]
    fn update_window_asks_for_a_check_unless_the_service_sent_a_running_state(cx: &mut TestAppContext) {
        // Nothing running: the window asks, and a state of an earlier check that arrived first never shows.
        let (dialog, window, requests) = drawn("EN", initial_view(None), cx);
        dialog.update(window, |dialog, cx| {
            dialog.set_view(view(UpdateStage::UpToDate, Some("26.12.2.1"), 0, 0, None), cx);
        });
        assert_eq!(
            dialog.read_with(window, |dialog, _| dialog.view().stage),
            UpdateStage::Checking
        );
        dialog.update(window, |dialog, cx| dialog.check_unless_running(cx));
        assert_eq!(sent(&requests), [PortalRequest::CheckForUpdates]);
        dialog.update(window, |dialog, cx| {
            dialog.set_view(view(UpdateStage::UpToDate, Some("26.12.2.1"), 0, 0, None), cx);
        });
        assert_eq!(
            dialog.read_with(window, |dialog, _| dialog.view().stage),
            UpdateStage::UpToDate
        );
        dialog.update(window, |dialog, cx| dialog.check_unless_running(cx));
        assert!(sent(&requests).is_empty(), "the decision is made once");

        // A running state: shown, and no second check is asked for.
        let (dialog, window, requests) = drawn("EN", initial_view(None), cx);
        dialog.update(window, |dialog, cx| {
            dialog.on_link_event(
                LinkEvent::Event(PortalEvent::UpdateState(view(
                    UpdateStage::Downloading,
                    Some("26.12.3.1"),
                    5,
                    10,
                    None,
                ))),
                cx,
            );
            dialog.check_unless_running(cx);
        });
        assert_eq!(
            dialog.read_with(window, |dialog, _| dialog.view().stage),
            UpdateStage::Downloading
        );
        assert!(sent(&requests).is_empty());
    }

    /// The compact window the service starts for its check shows that check, its end included, and asks for none; one tray click made
    /// two full checks in the 2026-12-16 Sandbox re-run.
    #[gpui_kit::test]
    fn update_window_started_for_a_check_shows_its_end_and_asks_for_none(cx: &mut TestAppContext) {
        let finished = view(UpdateStage::UpToDate, Some("26.12.2.1"), 0, 0, None);
        let focus_update = || {
            LinkEvent::Event(PortalEvent::Focus {
                page: Some(PortalPage::Update),
            })
        };

        // The check ended before the window was ready: the service's Focus on the Update page shows its end, and nothing is asked.
        let (dialog, window, requests) = drawn("EN", initial_view(None), cx);
        dialog.update(window, |dialog, cx| {
            dialog.on_link_event(LinkEvent::Event(PortalEvent::UpdateState(finished.clone())), cx);
        });
        assert_eq!(
            dialog.read_with(window, |dialog, _| dialog.view().stage),
            UpdateStage::Checking
        );
        dialog.update(window, |dialog, cx| dialog.on_link_event(focus_update(), cx));
        assert_eq!(
            dialog.read_with(window, |dialog, _| dialog.view().stage),
            UpdateStage::UpToDate
        );
        dialog.update(window, |dialog, cx| dialog.check_unless_running(cx));
        assert!(sent(&requests).is_empty(), "the service's check is shown, not repeated");

        // The Focus first: every later state shows, a failure included.
        let (dialog, window, requests) = drawn("EN", initial_view(None), cx);
        dialog.update(window, |dialog, cx| dialog.on_link_event(focus_update(), cx));
        dialog.update(window, |dialog, cx| {
            dialog.on_link_event(
                LinkEvent::Event(PortalEvent::UpdateState(failed(UpdateFailure::NoConnection))),
                cx,
            );
        });
        assert_eq!(
            dialog.read_with(window, |dialog, _| dialog.view().stage),
            UpdateStage::Failed
        );
        dialog.update(window, |dialog, cx| dialog.check_unless_running(cx));
        assert!(sent(&requests).is_empty());

        // A Focus without a page (the tray's Open) says nothing about a check: the window started by hand still asks, once.
        let (dialog, window, requests) = drawn("EN", initial_view(None), cx);
        dialog.update(window, |dialog, cx| {
            dialog.on_link_event(LinkEvent::Event(PortalEvent::UpdateState(finished.clone())), cx);
            dialog.on_link_event(LinkEvent::Event(PortalEvent::Focus { page: None }), cx);
        });
        assert_eq!(
            dialog.read_with(window, |dialog, _| dialog.view().stage),
            UpdateStage::Checking
        );
        dialog.update(window, |dialog, cx| dialog.check_unless_running(cx));
        assert_eq!(sent(&requests), [PortalRequest::CheckForUpdates]);
    }

    #[gpui_kit::test]
    fn update_a_check_stamps_the_last_checked_time_and_other_states_do_not(cx: &mut TestAppContext) {
        use gpui_kit::{AppContext as _, Context, Render, Window, base::Root, div};

        struct Host;
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui_kit::IntoElement {
                div()
            }
        }
        cx.update(gpui_kit::init);
        let (_, window) = cx.add_window_view(|window, cx| Root::new(cx.new(|_| Host), window, cx));
        window.update(|window, cx| {
            assert_eq!(
                super::last_checked(cx),
                None,
                "nothing is known before the settings arrive"
            );
            super::remember_time("0001-01-01T00:00:00", cx);
            super::on_state(view(UpdateStage::UpToDate, Some("26.12.2.1"), 0, 0, None), window, cx);
            assert_eq!(super::last_checked(cx).as_deref(), Some("0001-01-01T00:00:00"));
            super::on_state(initial_view(None), window, cx);
            let stamp = super::last_checked(cx).expect("a check stamps the time");
            assert_ne!(stamp, "0001-01-01T00:00:00");
            assert!(stamp.chars().any(|character| character.is_ascii_digit()), "{stamp}");
        });
    }

    #[test]
    fn update_a_dialog_starts_on_a_running_state_or_on_checking() {
        let running = view(UpdateStage::Downloading, Some("26.12.3.1"), 5, 10, None);
        assert_eq!(initial_view(Some(&running)), running);
        for finished in [
            view(UpdateStage::UpToDate, Some("26.12.2.1"), 0, 0, None),
            failed(UpdateFailure::Stopped),
        ] {
            assert_eq!(initial_view(Some(&finished)).stage, UpdateStage::Checking);
        }
        assert_eq!(initial_view(None).stage, UpdateStage::Checking);
    }

    /// The bounds of the parts the mirroring test compares.
    fn parts(code: &str, cx: &mut TestAppContext) -> [gpui_kit::Bounds<gpui_kit::Pixels>; 5] {
        let (_dialog, window, _requests) = drawn(code, failed(UpdateFailure::VerificationFailed), cx);
        [
            "update-icon",
            "update-heading",
            "update-close",
            "update-release",
            "update-retry",
        ]
        .map(|name| {
            window
                .debug_bounds(name)
                .unwrap_or_else(|| panic!("{code}: the window has {name}"))
        })
    }

    /// The window buttons are drawn only where the OS does not draw them itself: the tests read the same capability as the bar.
    fn app_draws_window_buttons() -> bool {
        !sucrose_platform::current().capabilities().system_window_buttons
    }

    #[gpui_kit::test]
    fn update_window_title_bar_draws_minimize_and_close_without_maximize(cx: &mut TestAppContext) {
        let width = f32::from(px(WINDOW_WIDTH));
        for code in ["EN", "AR"] {
            let (_dialog, window, _requests) = drawn(code, initial_view(None), cx);
            let minimize = window.debug_bounds("update-title-minimize");
            let close = window.debug_bounds("update-title-close");
            if !app_draws_window_buttons() {
                assert!(
                    minimize.is_none() && close.is_none(),
                    "{code}: the OS draws the buttons"
                );
                continue;
            }
            let (minimize, close) = (
                minimize.unwrap_or_else(|| panic!("{code}: Minimize is drawn")),
                close.unwrap_or_else(|| panic!("{code}: Close is drawn")),
            );
            if code == "EN" {
                assert!(minimize.right() <= close.left(), "English: Minimize is left of Close");
                assert!(
                    (f32::from(close.right()) - width).abs() < 0.5,
                    "English: Close ends at the window's right edge, so no Maximize is to its right"
                );
            } else {
                assert!(close.right() <= minimize.left(), "{code}: Close is left of Minimize");
                assert!(
                    f32::from(close.left()).abs() < 0.5,
                    "{code}: Close starts at the window's left edge"
                );
            }
            assert!(
                window.debug_bounds("window-title").is_some(),
                "{code}: the title is drawn"
            );
        }
        i18n::test_log::set_locale("en");
    }

    #[gpui_kit::test]
    fn update_window_title_close_stops_a_download_and_closes_the_window(cx: &mut TestAppContext) {
        let (_dialog, window, requests) =
            drawn("EN", view(UpdateStage::Downloading, Some("26.12.3.1"), 1, 10, None), cx);
        if !app_draws_window_buttons() {
            assert!(window.debug_bounds("update-title-close").is_none());
            return;
        }
        assert_eq!(window.update(|_, cx| cx.windows().len()), 1);
        let at = window
            .debug_bounds("update-title-close")
            .expect("Close is drawn")
            .center();
        window.simulate_click(at, Modifiers::none());
        window.run_until_parked();
        assert_eq!(sent(&requests), [PortalRequest::StopUpdate]);
        assert_eq!(cx.update(|cx| cx.windows().len()), 0, "the window is gone");
    }

    #[gpui_kit::test]
    fn update_window_minimizes_but_does_not_resize(cx: &mut TestAppContext) {
        let options = cx.update(|cx| super::window_options(false, cx));
        assert!(options.is_minimizable, "Minimize works");
        assert!(!options.is_resizable, "the window cannot be resized or maximized");
        assert!(options.focus);
        let quiet = cx.update(|cx| super::window_options(true, cx));
        assert!(!quiet.focus);
    }

    #[gpui_kit::test]
    fn rtl_update_dialog_mirrors(cx: &mut TestAppContext) {
        let middle = px(WINDOW_WIDTH / 2.);
        let [icon, heading, close, release, retry] = parts("EN", cx);
        assert!(
            icon.right() <= heading.left(),
            "English: the icon is left of the heading"
        );
        assert!(icon.left() < middle);
        assert!(
            close.right() <= release.left() && release.right() <= retry.left(),
            "English: Close, Open Release Page, then the primary Try Again"
        );
        let english_edge = retry.right();
        for code in ["AR", "HE"] {
            let [icon, heading, close, release, retry] = parts(code, cx);
            assert!(
                heading.right() <= icon.left(),
                "{code}: the heading is left of the icon"
            );
            assert!(icon.right() > middle, "{code}: the icon starts at the right");
            // The footer keeps the primary at the right edge, which is the start edge of a right-to-left reading order.
            assert!(
                close.right() <= release.left() && release.right() <= retry.left(),
                "{code}: the primary is the rightmost, first in reading order"
            );
            assert!(
                (f32::from(retry.right()) - f32::from(english_edge)).abs() < 0.5,
                "{code}: the primary is flush with the same edge as in English"
            );
        }
        // The version and the byte counts stay one left-to-right run each in a right-to-left sentence.
        i18n::test_log::set_locale("ar");
        let shown = state_of(&view(UpdateStage::Downloading, Some("26.12.3.1"), 512, 2048, None));
        let heading = shown.heading.text();
        let line = shown.line.expect("a line").text();
        for (text, value) in [
            (heading.as_ref(), "26.12.3.1"),
            (line.as_ref(), "512 B"),
            (line.as_ref(), "2.0 KB"),
            (line.as_ref(), "25%"),
        ] {
            assert!(
                text.contains(&i18n::isolated_value(value)),
                "{text:?} holds {value} as a run"
            );
        }
        i18n::test_log::set_locale("en");
    }
}
