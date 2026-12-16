//! The uninstaller dialog (SVC-04, D-10): the legacy question, three stacked choices (Uninstall and Keep Settings, Uninstall and Delete
//! Settings, Keep Sucrose with the focus), a progress page and the end page in three variants (removed, failed, removed with one entry
//! left after a refused Windows prompt). The quiet form `--uninstall -s` opens no window (it never reaches this module).
//!
//! The dialog checks for a Rust install before it asks anything ([`UninstallHost::installed`]): on a machine without one it shows the
//! not-installed page with Close only, and never the question. Everything it does to the machine goes through [`UninstallHost`], so the
//! tests run it on a fake and never touch a real install, the registry, the shortcuts or the data folder.

use std::{fmt, sync::Arc};

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, StyledExt as _, TitleBar,
    button::{Button, ButtonVariants as _},
    scroll::ScrollableElement as _,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::*;

use super::{Actions, LOGO_ASSET, SetupAssets, StartText as _, display_under_pointer, install_theme, row};
use crate::{
    i18n::Texts,
    layout::Layout,
    uninstall::{Choice, RealUninstallOs, UninstallOs as _, UninstallOutcome, run_uninstall, rust_install_present},
};

/// The width of the dialog (UI-SPEC "Installer window and uninstaller dialog").
pub const WINDOW_WIDTH: f32 = 480.0;

/// A page of the dialog; its name is what the setup log records (`uninstall page=<Page>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UninstallPage {
    /// No Rust install: nothing to remove.
    NotInstalled,
    /// The question.
    Question,
    /// The removal runs.
    Removing,
    /// Everything was removed.
    Removed,
    /// A step failed.
    Failed,
    /// Everything but one machine-wide entry was removed.
    EntryLeft,
}

impl fmt::Display for UninstallPage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::NotInstalled => "NotInstalled",
            Self::Question => "Question",
            Self::Removing => "Removing",
            Self::Removed => "Removed",
            Self::Failed => "Failed",
            Self::EntryLeft => "EntryLeft",
        })
    }
}

/// The height of the dialog on `page`; beyond it the body scrolls.
#[must_use]
pub const fn window_height(page: UninstallPage) -> f32 {
    match page {
        UninstallPage::Question => 480.0,
        UninstallPage::Removing => 280.0,
        UninstallPage::NotInstalled | UninstallPage::Removed => 320.0,
        UninstallPage::Failed => 340.0,
        UninstallPage::EntryLeft => 440.0,
    }
}

/// What the dialog asks of the machine. The real one is [`RealUninstallHost`]; a test passes a fake.
pub trait UninstallHost: Send + Sync + 'static {
    /// Whether a Rust install is there (the first look into the install folder; logs `uninstall not installed` when it is not).
    fn installed(&self) -> bool;
    /// Whether the permission note shows: a machine-wide entry exists (or cannot be read), so Windows will ask once.
    fn permission_note(&self) -> bool;
    /// Removes Sucrose with `choice`; runs off the window's thread.
    fn uninstall(&self, choice: Choice) -> UninstallOutcome;
}

/// The state of the dialog: the page and what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UninstallState {
    /// See [`UninstallPage::NotInstalled`].
    NotInstalled,
    /// See [`UninstallPage::Question`].
    Question {
        /// Whether the permission note shows.
        permission_note: bool,
    },
    /// See [`UninstallPage::Removing`].
    Removing(Choice),
    /// See [`UninstallPage::Removed`].
    Removed,
    /// See [`UninstallPage::Failed`].
    Failed {
        /// The technical text of the failure (it goes to the setup log, not to the page).
        details: String,
    },
    /// See [`UninstallPage::EntryLeft`].
    EntryLeft {
        /// One line per entry left: its setting and, for the Userinit value, its value.
        details: String,
    },
}

impl UninstallState {
    /// The page of this state.
    #[must_use]
    pub const fn page(&self) -> UninstallPage {
        match self {
            Self::NotInstalled => UninstallPage::NotInstalled,
            Self::Question { .. } => UninstallPage::Question,
            Self::Removing(_) => UninstallPage::Removing,
            Self::Removed => UninstallPage::Removed,
            Self::Failed { .. } => UninstallPage::Failed,
            Self::EntryLeft { .. } => UninstallPage::EntryLeft,
        }
    }
}

/// The height of the dialog in `state`.
#[must_use]
pub const fn height_of(state: &UninstallState) -> f32 {
    window_height(state.page())
}

/// The first state: the question when a Rust install is there, else the not-installed page. The install is looked for before
/// anything else is asked.
#[must_use]
pub fn initial_state(host: &dyn UninstallHost) -> UninstallState {
    if host.installed() {
        UninstallState::Question {
            permission_note: host.permission_note(),
        }
    } else {
        UninstallState::NotInstalled
    }
}

/// The setting names of the entries in `details` for the sentence of the end page: the last two parts of each setting's path
/// (`Winlogon Userinit`), joined by commas.
#[must_use]
pub fn entry_names(details: &str) -> String {
    details
        .lines()
        .filter_map(|line| {
            let setting = line.split_once(" = ").map_or(line, |(name, _)| name).trim();
            let parts: Vec<&str> = setting.rsplit('\\').take(2).collect();
            (!parts.is_empty()).then(|| parts.into_iter().rev().collect::<Vec<_>>().join(" "))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The dialog: one entity, one page at a time.
pub struct UninstallDialog {
    host: Arc<dyn UninstallHost>,
    texts: Texts,
    state: UninstallState,
    /// The choice of the last removal, kept for Try Again.
    choice: Option<Choice>,
    actions: Actions,
    keep_focus: FocusHandle,
    /// The focus moves to Keep Sucrose once, in the frame after the question is first drawn.
    focus_pending: bool,
    sized_for: Option<UninstallPage>,
    run: Option<Task<()>>,
}

impl UninstallDialog {
    /// A dialog on the first page the host's answers choose ([`initial_state`]).
    pub fn new(host: Arc<dyn UninstallHost>, texts: Texts, actions: Actions, cx: &mut Context<Self>) -> Self {
        let state = initial_state(host.as_ref());
        Self::with_state(host, state, texts, actions, cx)
    }

    /// A dialog on `state`, chosen by the caller (which sized the window for it).
    pub fn with_state(
        host: Arc<dyn UninstallHost>,
        state: UninstallState,
        texts: Texts,
        actions: Actions,
        cx: &mut Context<Self>,
    ) -> Self {
        tracing::info!("uninstall page={}", state.page());
        Self {
            host,
            texts,
            focus_pending: matches!(state, UninstallState::Question { .. }),
            state,
            choice: None,
            actions,
            keep_focus: cx.focus_handle(),
            sized_for: None,
            run: None,
        }
    }

    /// The state the dialog shows.
    #[must_use]
    pub const fn state(&self) -> &UninstallState {
        &self.state
    }

    /// The focus handle of Keep Sucrose.
    #[must_use]
    pub const fn keep_focus(&self) -> &FocusHandle {
        &self.keep_focus
    }

    /// Whether the window may close: not while the removal runs (a stopped removal would leave a half-removed install).
    #[must_use]
    pub const fn may_close(&self) -> bool {
        !matches!(self.state, UninstallState::Removing(_))
    }

    fn show(&mut self, state: UninstallState, cx: &mut Context<Self>) {
        self.state = state;
        tracing::info!("uninstall page={}", self.state.page());
        cx.notify();
    }

    /// Starts the removal with `choice` on its own thread and listens to it.
    fn start(&mut self, choice: Choice, cx: &mut Context<Self>) {
        self.choice = Some(choice);
        tracing::info!("uninstall dialog choice={choice}");
        self.show(UninstallState::Removing(choice), cx);
        let (sender, receiver) = async_channel::bounded::<UninstallOutcome>(1);
        let host = Arc::clone(&self.host);
        self.run = Some(cx.spawn(async move |this, cx| {
            if let Ok(outcome) = receiver.recv().await {
                let _ = this.update(cx, |this, cx| this.on_outcome(outcome, cx));
            }
        }));
        (self.actions.spawn)(Box::new(move || {
            let _ = sender.try_send(host.uninstall(choice));
        }));
    }

    /// A button of the question: runs the removal with `choice`.
    fn choose(&mut self, choice: Choice, cx: &mut Context<Self>) {
        if matches!(self.state, UninstallState::Question { .. }) {
            self.start(choice, cx);
        }
    }

    /// Try Again: the removal runs again with the choice made before.
    fn try_again(&mut self, cx: &mut Context<Self>) {
        if let (UninstallState::Failed { .. }, Some(choice)) = (&self.state, self.choice) {
            self.start(choice, cx);
        }
    }

    fn on_outcome(&mut self, outcome: UninstallOutcome, cx: &mut Context<Self>) {
        let state = match outcome {
            UninstallOutcome::Removed => UninstallState::Removed,
            UninstallOutcome::EntryLeft(details) => UninstallState::EntryLeft { details },
            UninstallOutcome::Failed(details) => {
                tracing::error!(%details, "uninstall failed");
                UninstallState::Failed { details }
            }
            UninstallOutcome::NotInstalled => UninstallState::NotInstalled,
        };
        self.show(state, cx);
    }

    /// Copy Entry Details: the setting and its value of every entry left, in English, as the engine named them.
    fn copy_entry(&mut self, cx: &mut Context<Self>) {
        if let UninstallState::EntryLeft { details } = &self.state {
            (self.actions.copy)(details.clone(), cx);
        }
    }

    /// The title bar: the logo and the legacy window title, and the close mark only. The mark goes through [`UninstallDialog::may_close`].
    fn title_bar(&self, cx: &mut Context<Self>) -> TitleBar {
        let rtl = self.texts.rtl();
        let bar = TitleBar::new().window_controls(false);
        let bar = if rtl { bar.pl(px(0.)).pr(px(12.)) } else { bar };
        let title = row(rtl)
            .flex_1()
            .items_center()
            .gap_2()
            .child(img(SharedString::from(LOGO_ASSET)).w(px(16.)).h(px(16.)).flex_none())
            .child(
                div()
                    .debug_selector(|| "window-title".to_string())
                    .text_xs()
                    .child(self.texts.tr("Undo.QuestionTitle")),
            );
        let close = super::title_close_mark(
            "uninstall-title-close",
            cx.listener(|this, _, window, _| {
                if this.may_close() {
                    window.remove_window();
                }
            }),
        );
        bar.child(row(rtl).w_full().items_center().child(title).child(close))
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

    /// The frame of every page: the logo, the title and the body (the content scrolls past the window), then the footer.
    fn frame(&self, title: String, content: Vec<AnyElement>, footer: Option<AnyElement>) -> AnyElement {
        let rtl = self.texts.rtl();
        let frame = v_flex()
            .flex_1()
            .min_h_0()
            .p_6()
            .gap_4()
            .text_start_in(rtl)
            .child(
                row(rtl).w_full().flex_none().child(
                    div()
                        .debug_selector(|| "uninstall-logo".to_string())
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
                                .debug_selector(|| "uninstall-title".to_string())
                                .text_xl()
                                .font_semibold()
                                .child(title),
                        )
                        .children(content),
                ),
            );
        match footer {
            Some(footer) => frame.child(footer).into_any_element(),
            None => frame.into_any_element(),
        }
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

    fn footer_button(
        &self,
        id: &'static str,
        label: String,
        primary: bool,
        on_click: ClickHandler,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let button = Button::new(id).label(label);
        let button = if primary { button.primary() } else { button.outline() };
        div()
            .debug_selector(move || id.to_owned())
            .child(button.on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx))))
            .into_any_element()
    }

    fn close_button(&self, primary: bool, cx: &mut Context<Self>) -> AnyElement {
        self.footer_button(
            "uninstall-close",
            self.texts.tr("Setup.Uninstall.Close"),
            primary,
            |_, window, _| window.remove_window(),
            cx,
        )
    }

    /// A full-width button of the stacked choices.
    fn choice_button(
        &self,
        button: Button,
        id: &'static str,
        on_click: ClickHandler,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .debug_selector(move || id.to_owned())
            .w_full()
            .child(
                button
                    .w_full()
                    .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx))),
            )
            .into_any_element()
    }

    fn question_page(&self, permission_note: bool, cx: &mut Context<Self>) -> AnyElement {
        let texts = self.texts;
        let mut content = vec![
            self.body_text("uninstall-body", texts.tr("Undo.QuestionMessage")),
            self.muted_text("uninstall-choice-keep", texts.tr("Setup.Uninstall.ChoiceKeep"), cx),
            self.muted_text("uninstall-choice-delete", texts.tr("Setup.Uninstall.ChoiceDelete"), cx),
        ];
        if permission_note {
            content.push(self.muted_text("uninstall-permission", texts.tr("Setup.Uninstall.PermissionNote"), cx));
        }
        let buttons = v_flex()
            .w_full()
            .gap_2()
            .child(
                self.choice_button(
                    Button::new("uninstall-keep-settings")
                        .label(texts.tr("Setup.Uninstall.KeepSettings"))
                        .primary(),
                    "uninstall-keep-settings",
                    |this, _, cx| this.choose(Choice::KeepSettings, cx),
                    cx,
                ),
            )
            .child(
                self.choice_button(
                    Button::new("uninstall-delete-settings")
                        .label(texts.tr("Setup.Uninstall.DeleteSettings"))
                        .danger(),
                    "uninstall-delete-settings",
                    |this, _, cx| this.choose(Choice::DeleteSettings, cx),
                    cx,
                ),
            )
            .child(
                self.choice_button(
                    Button::new("uninstall-keep")
                        .label(texts.tr("Setup.Uninstall.KeepSucrose"))
                        .ghost()
                        .track_focus(&self.keep_focus),
                    "uninstall-keep",
                    |_, window, _| window.remove_window(),
                    cx,
                ),
            )
            .into_any_element();
        content.push(buttons);
        self.frame(texts.tr("Setup.Uninstall.Title"), content, None)
    }

    fn removing_page(&self, cx: &App) -> AnyElement {
        let texts = self.texts;
        let line = row(texts.rtl())
            .debug_selector(|| "uninstall-removing".to_string())
            .w_full()
            .gap_2()
            .items_center()
            .text_sm()
            .child(Spinner::new().with_size(px(16.)).color(cx.theme().primary))
            .child(texts.tr("Setup.Uninstall.Removing"))
            .into_any_element();
        self.frame(texts.tr("Setup.Uninstall.Title"), vec![line], None)
    }

    fn page_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let texts = self.texts;
        match self.state.clone() {
            UninstallState::Question { permission_note } => self.question_page(permission_note, cx),
            UninstallState::Removing(_) => self.removing_page(cx),
            UninstallState::NotInstalled => {
                let footer = self.footer(vec![self.close_button(true, cx)]);
                self.frame(
                    texts.tr("Setup.Uninstall.NotInstalled.Title"),
                    vec![self.body_text("uninstall-not-installed", texts.tr("Setup.Uninstall.NotInstalled.Body"))],
                    Some(footer),
                )
            }
            UninstallState::Removed => {
                let footer = self.footer(vec![self.close_button(true, cx)]);
                self.frame(texts.tr("Setup.Uninstall.Removed"), Vec::new(), Some(footer))
            }
            UninstallState::Failed { .. } => {
                let footer = self.footer(vec![
                    self.close_button(false, cx),
                    self.footer_button(
                        "uninstall-try-again",
                        texts.tr("Setup.Error.TryAgain"),
                        true,
                        |this, _, cx| this.try_again(cx),
                        cx,
                    ),
                ]);
                self.frame(
                    texts.tr("Setup.Uninstall.Failed.Title"),
                    vec![self.body_text("uninstall-failed-body", texts.tr("Setup.Uninstall.Failed.Body"))],
                    Some(footer),
                )
            }
            UninstallState::EntryLeft { details } => {
                let body = texts.tr_with("Setup.Uninstall.EntryLeft.Body", &[("entry", &entry_names(&details))]);
                let footer = self.footer(vec![
                    self.footer_button(
                        "uninstall-copy-entry",
                        texts.tr("Setup.Uninstall.CopyEntry"),
                        false,
                        |this, _, cx| this.copy_entry(cx),
                        cx,
                    ),
                    self.close_button(true, cx),
                ]);
                self.frame(
                    texts.tr("Setup.Uninstall.EntryLeft.Title"),
                    vec![self.body_text("uninstall-entry-body", body)],
                    Some(footer),
                )
            }
        }
    }
}

/// What a button does: it gets the dialog, the GPUI window and the context.
type ClickHandler = fn(&mut UninstallDialog, &mut Window, &mut Context<UninstallDialog>);

impl Render for UninstallDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.state.page();
        if self.sized_for != Some(page) {
            self.sized_for = Some(page);
            window.resize(size(px(WINDOW_WIDTH), px(window_height(page))));
        }
        // The focus moves once, to Keep Sucrose, in the frame after the question is first drawn (docs/GPUI.md).
        if self.focus_pending && page == UninstallPage::Question {
            self.focus_pending = false;
            let handle = self.keep_focus.clone();
            window.on_next_frame(move |window, cx| window.focus(&handle, cx));
        }
        let background = cx.theme().background;
        let foreground = cx.theme().foreground;
        let body = self.page_body(cx);
        let title_bar = self.title_bar(cx);
        v_flex()
            .size_full()
            .bg(background)
            .text_color(foreground)
            .child(title_bar)
            .child(body)
    }
}

/// The real host: the install root of the current user and the real OS layer.
#[derive(Debug, Default)]
pub struct RealUninstallHost {
    os: RealUninstallOs,
}

impl RealUninstallHost {
    /// A host on the real OS.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl UninstallHost for RealUninstallHost {
    fn installed(&self) -> bool {
        Layout::for_current_user().is_ok_and(|layout| rust_install_present(&layout, &self.os))
    }

    fn permission_note(&self) -> bool {
        Layout::for_current_user().is_ok_and(|layout| {
            self.os
                .machine_entries(&layout.service_exe())
                .map_or(true, |entries| entries.any())
        })
    }

    fn uninstall(&self, choice: Choice) -> UninstallOutcome {
        match Layout::for_current_user() {
            Ok(layout) => run_uninstall(&layout, choice, false, &self.os),
            Err(error) => UninstallOutcome::Failed(error.to_string()),
        }
    }
}

/// The options of the window: 480 px wide, not resizable, centered on the monitor under the pointer, opaque, without focus when an
/// automated check asks.
fn window_options(texts: Texts, page: UninstallPage, no_focus: bool, cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(
        display_under_pointer(cx),
        size(px(WINDOW_WIDTH), px(window_height(page))),
        cx,
    );
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: None,
        is_resizable: false,
        is_minimizable: false,
        focus: !no_focus,
        window_background: WindowBackgroundAppearance::Opaque,
        titlebar: Some(TitlebarOptions {
            title: Some(texts.tr("Undo.QuestionTitle").into()),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}

/// Runs the uninstaller dialog until it closes. The install is looked for before the window opens ([`initial_state`]); on a machine
/// without a Rust install it opens on the not-installed page.
pub fn run_uninstall_window(host: Arc<dyn UninstallHost>, no_focus: bool) {
    let state = initial_state(host.as_ref());
    tracing::info!(page = %state.page(), "uninstall window starts");
    gpui_kit::application().with_assets(SetupAssets).run(move |cx| {
        gpui_kit::init(cx);
        let language = crate::i18n::apply_os_language(sucrose_platform::current().os_ui_language(), cx);
        let texts = Texts::new(language);
        install_theme(cx);
        // The window is the whole process: when it closes, the process ends.
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let options = window_options(texts, state.page(), no_focus, cx);
        let task = gpui_kit::open_window(options, cx, move |window, cx| {
            let entity = cx.new(|cx| UninstallDialog::with_state(host, state, texts, Actions::system(), cx));
            let weak = entity.downgrade();
            window.on_window_should_close(cx, move |_, cx| {
                weak.update(cx, |dialog, _| dialog.may_close()).unwrap_or(true)
            });
            entity
        });
        cx.spawn(async move |cx| match task.await {
            Ok(_) => {
                if !no_focus {
                    cx.update(|cx| cx.activate(true));
                }
            }
            Err(error) => {
                tracing::error!(error = %super::error_chain(&error), "cannot open the uninstaller window");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

#[cfg(test)]
mod tests {
    use std::{
        cell::RefCell,
        rc::Rc,
        sync::{Arc, Mutex},
    };

    use gpui_kit::{Entity, TestAppContext, VisualTestContext, px, size};
    use sucrose_core::language::Language;

    use super::{UninstallDialog, UninstallHost, UninstallPage, UninstallState, entry_names, height_of};
    use crate::ui::tests::{press_left, release_left};
    use crate::{
        i18n::Texts,
        ui::Actions,
        uninstall::{Choice, UninstallOutcome},
    };

    /// A host that records every choice and answers what the test scripted; nothing reaches a real install.
    struct FakeHost {
        installed: bool,
        note: bool,
        /// The outcomes handed out in order; the last one repeats.
        outcomes: Mutex<Vec<UninstallOutcome>>,
        calls: Mutex<Vec<Choice>>,
    }

    impl FakeHost {
        fn new(installed: bool, outcomes: Vec<UninstallOutcome>) -> Arc<Self> {
            Arc::new(Self {
                installed,
                note: false,
                outcomes: Mutex::new(outcomes),
                calls: Mutex::new(Vec::new()),
            })
        }

        fn calls(&self) -> Vec<Choice> {
            self.calls.lock().expect("the calls").clone()
        }
    }

    impl UninstallHost for FakeHost {
        fn installed(&self) -> bool {
            self.installed
        }

        fn permission_note(&self) -> bool {
            self.note
        }

        fn uninstall(&self, choice: Choice) -> UninstallOutcome {
            self.calls.lock().expect("the calls").push(choice);
            let mut outcomes = self.outcomes.lock().expect("the outcomes");
            if outcomes.len() > 1 {
                outcomes.remove(0)
            } else {
                outcomes.first().cloned().unwrap_or(UninstallOutcome::Removed)
            }
        }
    }

    /// What the dialog asked its surroundings to do.
    #[derive(Default)]
    struct Calls {
        copied: Vec<String>,
    }

    /// Actions that record: the clipboard is a list, and the removal runs at once on the calling thread (`inline`) or never.
    fn recording(inline: bool) -> (Actions, Rc<RefCell<Calls>>) {
        let calls = Rc::new(RefCell::new(Calls::default()));
        let copied = Rc::clone(&calls);
        let actions = Actions {
            copy: Rc::new(move |text, _| copied.borrow_mut().copied.push(text)),
            spawn: Rc::new(move |job| {
                if inline {
                    job();
                }
            }),
        };
        (actions, calls)
    }

    fn settle(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
        });
        window.run_until_parked();
    }

    /// The dialog on `host` in the language of `code`, drawn twice (the focus moves in the frame after the first).
    fn drawn<'a>(
        code: &str,
        host: &Arc<FakeHost>,
        inline: bool,
        cx: &'a mut TestAppContext,
    ) -> (Entity<UninstallDialog>, &'a mut VisualTestContext, Rc<RefCell<Calls>>) {
        cx.update(gpui_kit::init);
        let language = Language::from_code(code).expect("one of the 25 languages");
        cx.update(|cx| crate::i18n::apply_direction(language, cx));
        let (actions, calls) = recording(inline);
        let shared: Arc<dyn UninstallHost> = host.clone();
        let (entity, window) =
            cx.add_window_view(move |_, cx| UninstallDialog::new(shared, Texts::new(language), actions, cx));
        window.simulate_resize(size(
            px(super::WINDOW_WIDTH),
            px(super::window_height(UninstallPage::Question)),
        ));
        settle(window);
        settle(window);
        (entity, window, calls)
    }

    fn state_of(entity: &Entity<UninstallDialog>, window: &VisualTestContext) -> UninstallState {
        entity.read_with(window, |dialog, _| dialog.state().clone())
    }

    #[gpui_kit::test]
    fn the_question_has_three_buttons_and_focus_on_keep_sucrose(cx: &mut TestAppContext) {
        let host = FakeHost::new(true, vec![UninstallOutcome::Removed]);
        let (entity, window, _calls) = drawn("EN", &host, false, cx);
        assert_eq!(
            state_of(&entity, window),
            UninstallState::Question { permission_note: false }
        );
        let keep_settings = window
            .debug_bounds("uninstall-keep-settings")
            .expect("Uninstall and Keep Settings");
        let delete_settings = window
            .debug_bounds("uninstall-delete-settings")
            .expect("Uninstall and Delete Settings");
        let keep = window.debug_bounds("uninstall-keep").expect("Keep Sucrose");
        assert!(
            keep_settings.bottom() <= delete_settings.top() && delete_settings.bottom() <= keep.top(),
            "three stacked buttons in the order of the spec: {keep_settings:?} {delete_settings:?} {keep:?}"
        );
        for bounds in [keep_settings, delete_settings, keep] {
            assert!(
                bounds.size.width >= px(super::WINDOW_WIDTH - 2. * 24. - 2.),
                "full width: {bounds:?}"
            );
        }
        for selector in ["uninstall-body", "uninstall-choice-keep", "uninstall-choice-delete"] {
            assert!(window.debug_bounds(selector).is_some(), "the question has {selector}");
        }
        assert!(
            window.debug_bounds("uninstall-permission").is_none(),
            "no note without a machine entry"
        );
        let focus = entity.read_with(window, |dialog, _| dialog.keep_focus().clone());
        assert!(
            window.update(|window, _| focus.is_focused(window)),
            "the focus lands on Keep Sucrose"
        );
        assert!(host.calls().is_empty(), "nothing is removed before a choice");
        assert_eq!(
            crate::i18n::tr_in("en", "Undo.QuestionMessage"),
            "Do you really want to uninstall Sucrose Wallpaper Engine?",
            "the question is the legacy one"
        );

        // The permission note appears only when a machine entry needs the prompt.
        let mut noted = FakeHost::new(true, vec![UninstallOutcome::Removed]);
        Arc::get_mut(&mut noted).expect("one owner").note = true;
        let (entity, window, _calls) = drawn("EN", &noted, false, cx);
        assert_eq!(
            state_of(&entity, window),
            UninstallState::Question { permission_note: true }
        );
        assert!(window.debug_bounds("uninstall-permission").is_some());

        // A machine without a Rust install never gets the question: only the not-installed page with Close.
        let none = FakeHost::new(false, vec![UninstallOutcome::Removed]);
        let (entity, window, _calls) = drawn("EN", &none, false, cx);
        assert_eq!(state_of(&entity, window), UninstallState::NotInstalled);
        assert!(window.debug_bounds("uninstall-close").is_some());
        for selector in ["uninstall-keep-settings", "uninstall-delete-settings", "uninstall-keep"] {
            assert!(window.debug_bounds(selector).is_none(), "{selector} is not offered");
        }
        assert!(none.calls().is_empty());
    }

    /// G-05-18: on Windows a press on a title-bar child arrives as a caption press, and gpui-pre-windows hands it to `DefWindowProc`,
    /// whose move loop swallows the release, unless a listener stopped it. The test platform has no move loop, so the test checks the
    /// dispatch result that gpui-pre-windows reads, then that the release closes the window (and not while the removal runs).
    #[gpui_kit::test]
    fn uninstall_title_close_mark_closes_on_one_click(cx: &mut TestAppContext) {
        let host = FakeHost::new(true, vec![UninstallOutcome::Removed]);
        let (entity, window, _calls) = drawn("EN", &host, false, cx);
        assert_eq!(
            state_of(&entity, window),
            UninstallState::Question { permission_note: false }
        );
        let windows = window.cx.windows().len();
        let at = window
            .debug_bounds("uninstall-title-close")
            .expect("the close mark")
            .center();
        let (propagate, prevented) = press_left(window, at);
        assert!(
            !propagate,
            "the press on the close mark is stopped (G-05-18): otherwise Windows starts a caption move that swallows the release"
        );
        assert!(prevented, "the press on the close mark prevents the default");
        release_left(window, at);
        assert_eq!(window.cx.windows().len(), windows - 1, "one click closes the window");
        assert!(host.calls().is_empty(), "nothing is removed by closing the question");

        // While the removal runs the press is still stopped and the window stays open.
        let host = FakeHost::new(true, vec![UninstallOutcome::Removed]);
        let (entity, window, _calls) = drawn("EN", &host, false, cx);
        entity.update(window, |dialog, cx| dialog.choose(Choice::KeepSettings, cx));
        settle(window);
        assert_eq!(
            state_of(&entity, window),
            UninstallState::Removing(Choice::KeepSettings)
        );
        let windows = window.cx.windows().len();
        let at = window
            .debug_bounds("uninstall-title-close")
            .expect("the close mark")
            .center();
        let (propagate, _) = press_left(window, at);
        assert!(
            !propagate,
            "the press on the close mark is stopped (G-05-18), also while the removal runs"
        );
        release_left(window, at);
        assert_eq!(window.cx.windows().len(), windows, "no close while removing");
        assert_eq!(
            state_of(&entity, window),
            UninstallState::Removing(Choice::KeepSettings)
        );
    }

    #[gpui_kit::test]
    fn each_choice_runs_the_uninstall_with_its_mode(cx: &mut TestAppContext) {
        for (choice, name) in [(Choice::KeepSettings, "keep"), (Choice::DeleteSettings, "delete")] {
            let host = FakeHost::new(true, vec![UninstallOutcome::Removed]);
            let (entity, window, _calls) = drawn("EN", &host, true, cx);
            entity.update(window, |dialog, cx| dialog.choose(choice, cx));
            settle(window);
            assert_eq!(host.calls(), [choice], "{name}: the removal runs once with its mode");
            assert_eq!(state_of(&entity, window), UninstallState::Removed, "{name}");
        }
        // While it runs the page shows the progress line, and the window cannot be closed.
        let host = FakeHost::new(true, vec![UninstallOutcome::Removed]);
        let (entity, window, _calls) = drawn("EN", &host, false, cx);
        entity.update(window, |dialog, cx| dialog.choose(Choice::KeepSettings, cx));
        settle(window);
        assert_eq!(
            state_of(&entity, window),
            UninstallState::Removing(Choice::KeepSettings)
        );
        assert!(window.debug_bounds("uninstall-removing").is_some());
        assert!(
            !entity.read_with(window, |dialog, _| dialog.may_close()),
            "no close while removing"
        );
        assert!(window.debug_bounds("uninstall-keep-settings").is_none());
    }

    #[gpui_kit::test]
    fn the_end_page_has_removed_failed_and_entry_left_variants(cx: &mut TestAppContext) {
        // Removed: only Close.
        let host = FakeHost::new(true, vec![UninstallOutcome::Removed]);
        let (entity, window, _calls) = drawn("EN", &host, true, cx);
        entity.update(window, |dialog, cx| dialog.choose(Choice::KeepSettings, cx));
        settle(window);
        assert!(window.debug_bounds("uninstall-close").is_some());
        assert!(window.debug_bounds("uninstall-try-again").is_none());
        assert!(window.debug_bounds("uninstall-copy-entry").is_none());

        // Failed: Try Again and Close; Try Again runs the removal again with the same mode.
        let host = FakeHost::new(
            true,
            vec![
                UninstallOutcome::Failed("startup task: denied".to_owned()),
                UninstallOutcome::Removed,
            ],
        );
        let (entity, window, _calls) = drawn("EN", &host, true, cx);
        entity.update(window, |dialog, cx| dialog.choose(Choice::DeleteSettings, cx));
        settle(window);
        assert!(matches!(state_of(&entity, window), UninstallState::Failed { .. }));
        for selector in ["uninstall-try-again", "uninstall-close"] {
            assert!(
                window.debug_bounds(selector).is_some(),
                "the failed page has {selector}"
            );
        }
        assert!(window.debug_bounds("uninstall-copy-entry").is_none());
        entity.update(window, |dialog, cx| dialog.try_again(cx));
        settle(window);
        assert_eq!(host.calls(), [Choice::DeleteSettings, Choice::DeleteSettings]);
        assert_eq!(state_of(&entity, window), UninstallState::Removed);

        // One entry left: Copy Entry Details and Close, naming the entry.
        let details =
            r"HKLM\Software\Microsoft\Windows NT\CurrentVersion\Winlogon\Userinit = C:\WINDOWS\system32\userinit.exe,"
                .to_owned();
        let host = FakeHost::new(true, vec![UninstallOutcome::EntryLeft(details.clone())]);
        let (entity, window, _calls) = drawn("EN", &host, true, cx);
        entity.update(window, |dialog, cx| dialog.choose(Choice::KeepSettings, cx));
        settle(window);
        assert_eq!(state_of(&entity, window), UninstallState::EntryLeft { details });
        for selector in ["uninstall-copy-entry", "uninstall-close", "uninstall-entry-body"] {
            assert!(
                window.debug_bounds(selector).is_some(),
                "the entry-left page has {selector}"
            );
        }
        assert!(window.debug_bounds("uninstall-try-again").is_none());
        assert_eq!(
            entry_names(r"HKLM\Software\Microsoft\Windows NT\CurrentVersion\Winlogon\Userinit = x"),
            "Winlogon Userinit"
        );
        assert_eq!(
            entry_names("HKLM\\Software\\Sucrose\\PowerOverride\nHKLM\\Software\\Sucrose\\UserinitBackup"),
            "Sucrose PowerOverride, Sucrose UserinitBackup"
        );
        assert!(height_of(&UninstallState::NotInstalled) > 0.0);
    }

    #[gpui_kit::test]
    fn copy_entry_details_copies_the_setting_and_its_value(cx: &mut TestAppContext) {
        let details = r"HKLM\Software\Microsoft\Windows NT\CurrentVersion\Winlogon\Userinit = C:\WINDOWS\system32\userinit.exe,C:\Somewhere\sucrose.exe,".to_owned();
        let host = FakeHost::new(true, vec![UninstallOutcome::EntryLeft(details.clone())]);
        let (entity, window, calls) = drawn("EN", &host, true, cx);
        entity.update(window, |dialog, cx| dialog.choose(Choice::KeepSettings, cx));
        settle(window);

        entity.update(window, |dialog, cx| dialog.copy_entry(cx));

        let copied = calls.borrow().copied.clone();
        assert_eq!(
            copied,
            [details],
            "the setting and its value, in English, as the engine named them"
        );
    }

    #[gpui_kit::test]
    fn rtl_uninstall_dialog_mirrors(cx: &mut TestAppContext) {
        let middle = px(super::WINDOW_WIDTH / 2.);
        // The logo sits at the start edge: left in English, right in Arabic and Hebrew.
        let host = FakeHost::new(true, vec![UninstallOutcome::Removed]);
        let (_entity, window, _calls) = drawn("EN", &host, false, cx);
        assert!(window.debug_bounds("uninstall-logo").expect("the logo").left() < middle);
        for code in ["AR", "HE"] {
            let (_entity, window, _calls) = drawn(code, &host, false, cx);
            assert!(
                window.debug_bounds("uninstall-logo").expect("the logo").right() > middle,
                "{code}"
            );
            // The stacked buttons are full width in both directions.
            let button = window.debug_bounds("uninstall-keep").expect("Keep Sucrose");
            assert!(button.left() < middle && button.right() > middle, "{code}: full width");
        }
        // The end page's footer: Copy Entry Details first, Close (primary) last in reading order.
        let details = "HKLM\\Software\\Sucrose\\UserinitBackup".to_owned();
        let end = |code: &str, cx: &mut TestAppContext| {
            let host = FakeHost::new(true, vec![UninstallOutcome::EntryLeft(details.clone())]);
            let (entity, window, _calls) = drawn(code, &host, true, cx);
            entity.update(window, |dialog, cx| dialog.choose(Choice::KeepSettings, cx));
            settle(window);
            (
                window.debug_bounds("uninstall-copy-entry").expect("Copy Entry Details"),
                window.debug_bounds("uninstall-close").expect("Close"),
            )
        };
        let (copy, close) = end("EN", cx);
        assert!(
            copy.right() <= close.left() && close.right() > middle,
            "English: Close is last at the right"
        );
        for code in ["AR", "HE"] {
            let (copy, close) = end(code, cx);
            assert!(
                close.right() <= copy.left() && close.left() < middle,
                "{code}: Close is first from the left"
            );
        }
    }
}
