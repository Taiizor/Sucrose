//! The crash dialog (SVC-05, D-31): the window of `sucrose-portal.exe --crash`, the separate process a crashed Portal starts ([`crate::crash`]).
//!
//! It shows a 520 px window titled "Sucrose Watchdog" (the legacy `Watchdog.WindowTitle`): `CircleAlert` beside the heading, the body, the
//! reporting line, an expandable details panel (at most 160 px high, scrolling, selectable text, a Copy Details button) and a footer with
//! Show Details and Get Help at the start side and Close and Restart Sucrose (primary) at the end side. It opens with the system error sound.
//! It has no service link: what it shows comes from the payload on its stdin. When the window cannot be drawn the native message box shows
//! the UI-SPEC fallback text. Everything the dialog does outside its window (the clipboard, the browser, the restart) goes through
//! [`Actions`], so a test records the calls and never touches the maintainer's clipboard, browser or processes.

use std::{
    process::ExitCode,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, TitleBar,
    button::{Button, ButtonVariants as _},
    scroll::ScrollableElement as _,
    text::TextView,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::{
    language::{Language, Source},
    settings::ThemeMode,
};

use crate::{
    crash::{self, CrashPayload, Outcome},
    dialogs::urls,
    i18n::{self, tr, tr_plain},
    theme::{self, Mirror as _, Run},
};

/// The width of the window (UI-SPEC Layout "Crash dialog and notices").
pub const DIALOG_WIDTH: f32 = 520.0;
/// The height of the window with the details hidden.
const CLOSED_HEIGHT: f32 = 320.0;
/// The height of the window with the details shown: the panel and the gap above it are added.
const OPEN_HEIGHT: f32 = CLOSED_HEIGHT + DETAILS_MAX_HEIGHT + 16.0;
/// The details panel is at most this high and scrolls beyond it.
pub const DETAILS_MAX_HEIGHT: f32 = 160.0;

/// What the dialog shows: the reporting line and the details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogContent {
    /// Whether a report was saved: the reporting line says so, or says nothing was saved or sent.
    pub reporting: bool,
    /// The details text, or `None` when the crash left none (the dialog then shows the empty line).
    pub details: Option<String>,
}

impl DialogContent {
    /// The content for `payload` after its report was (`saved`) or was not written. The line says what happened: a report that was
    /// allowed but could not be written counts as not saved.
    #[must_use]
    pub fn new(payload: &CrashPayload, saved: bool) -> Self {
        Self {
            reporting: saved,
            details: details_text(payload),
        }
    }

    /// The key of the reporting line.
    #[must_use]
    pub const fn reporting_key(&self) -> &'static str {
        if self.reporting {
            "Portal.Crash.ReportOn"
        } else {
            "Portal.Crash.ReportOff"
        }
    }
}

/// The details of a crash as the legacy dialog showed them (the `ErrorMessage` line and the message, then the `StackTrace` line and the
/// trace), or `None` when there is nothing to show. Every line is its own run in its own direction, so an English message in an Arabic
/// dialog still reads left to right.
fn details_text(payload: &CrashPayload) -> Option<String> {
    let message = payload.message.trim();
    let location = payload.location.trim();
    let backtrace = payload.backtrace.trim();
    if message.is_empty() && location.is_empty() && backtrace.is_empty() {
        return None;
    }
    let mut lines = vec![tr_plain("Watchdog.ErrorMessage")];
    lines.extend(
        [message, location]
            .into_iter()
            .filter(|line| !line.is_empty())
            .map(str::to_owned),
    );
    if !backtrace.is_empty() {
        lines.push(String::new());
        lines.push(tr_plain("Watchdog.StackTrace"));
        lines.extend(backtrace.lines().map(str::to_owned));
    }
    Some(lines.join("\n"))
}

/// The panel's text as one fenced block for the selectable text view: the fence is longer than any run of backticks inside it, so no
/// text can end the block early, and each line carries the run of its own direction in a right-to-left dialog.
fn fenced(text: &str) -> String {
    let longest = text
        .split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    let body: Vec<String> = text
        .lines()
        .map(|line| {
            if line.is_empty() {
                String::new()
            } else {
                theme::bidi_wrap(line, Run::FirstStrong)
            }
        })
        .collect();
    format!("{fence}\n{}\n{fence}", body.join("\n"))
}

/// Puts text on the clipboard.
pub type CopySink = Rc<dyn Fn(String, &mut App)>;

/// Opens an https address in the browser.
pub type LinkOpener = Rc<dyn Fn(&str, &mut App)>;

/// What the dialog does outside its window.
#[derive(Clone)]
pub struct Actions {
    /// Puts text on the clipboard (Copy Details).
    pub copy: CopySink,
    /// Opens an https address in the browser (Get Help).
    pub open_url: LinkOpener,
    /// Starts the Portal again (Restart Sucrose).
    pub restart: Rc<dyn Fn()>,
}

impl Actions {
    /// The real ones: the system clipboard, the browser and a new Portal process.
    #[must_use]
    pub fn system() -> Self {
        Self {
            copy: Rc::new(|text, cx| cx.write_to_clipboard(ClipboardItem::new_string(text))),
            open_url: Rc::new(|url, cx| cx.open_url(url)),
            restart: Rc::new(restart_portal),
        }
    }
}

/// Starts `sucrose-portal.exe` again, without the crash-test variable.
fn restart_portal() {
    let started = std::env::current_exe().and_then(|exe| {
        let mut command = crash::restart_command(&exe);
        sucrose_platform::spawn_detached(&mut command).map(|_| ())
    });
    match started {
        Ok(()) => tracing::info!("the Portal was started again from the crash dialog"),
        Err(error) => tracing::warn!(kind = ?error.kind(), "the Portal could not be started again"),
    }
}

/// The crash dialog.
pub struct CrashDialog {
    content: DialogContent,
    actions: Actions,
    /// Whether the details panel is shown.
    open: bool,
    /// Whether the details were just copied (the button shows a check).
    copied: bool,
}

impl CrashDialog {
    /// A dialog for `content` whose actions are `actions`.
    #[must_use]
    pub const fn new(content: DialogContent, actions: Actions) -> Self {
        Self {
            content,
            actions,
            open: false,
            copied: false,
        }
    }

    /// The text of the panel: the details or the empty line.
    fn panel_text(&self) -> String {
        self.content
            .details
            .clone()
            .unwrap_or_else(|| tr_plain("Portal.Crash.Empty"))
    }

    /// Shows or hides the details panel and sizes the window for it.
    fn toggle_details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = !self.open;
        let height = if self.open { OPEN_HEIGHT } else { CLOSED_HEIGHT };
        window.resize(size(px(DIALOG_WIDTH), px(height)));
        cx.notify();
    }

    /// Puts the details (or the empty line) on the clipboard.
    fn copy_details(&mut self, cx: &mut Context<Self>) {
        (self.actions.copy)(self.panel_text(), cx);
        self.copied = true;
        cx.notify();
    }

    fn get_help(&self, cx: &mut Context<Self>) {
        (self.actions.open_url)(urls::DOCUMENTATION, cx);
    }

    /// Starts the Portal again and closes the dialog.
    fn restart(&self, window: &mut Window) {
        (self.actions.restart)();
        window.remove_window();
    }

    fn details_panel(&self, cx: &Context<Self>) -> impl IntoElement {
        let tip = if self.copied {
            tr("Portal.Crash.Copied")
        } else {
            tr("Portal.Crash.CopyDetails")
        };
        let icon = if self.copied { IconName::Check } else { IconName::Copy };
        theme::row()
            .id("crash-details")
            .debug_selector(|| "crash-details".to_string())
            .w_full()
            .max_h(px(DETAILS_MAX_HEIGHT))
            .rounded(px(8.))
            .bg(cx.theme().secondary)
            .p_2()
            .gap_2()
            .items_start()
            .child(
                div()
                    .debug_selector(|| "crash-details-text".to_string())
                    .flex_1()
                    .min_w_0()
                    .max_h(px(DETAILS_MAX_HEIGHT - 16.0))
                    .text_start()
                    .text_xs()
                    .overflow_y_scrollbar()
                    .child(TextView::markdown("crash-details-view", fenced(&self.panel_text())).selectable(true)),
            )
            .child(
                div().flex_none().child(
                    Button::new("crash-copy")
                        .ghost()
                        .icon(Icon::new(icon))
                        .tooltip(tip) // tooltip: Portal.Crash.CopyDetails Portal.Crash.Copied
                        .on_click(cx.listener(|this, _, _, cx| this.copy_details(cx))),
                ),
            )
    }
}

impl Render for CrashDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let heading = theme::row()
            .gap_3()
            .items_center()
            .child(
                div().debug_selector(|| "crash-icon".to_string()).flex_none().child(
                    Icon::new(IconName::CircleAlert)
                        .with_size(px(24.))
                        .text_color(theme.danger),
                ),
            )
            .child(
                div()
                    .debug_selector(|| "crash-title".to_string())
                    .text_base()
                    .font_semibold()
                    .child(tr("Portal.Crash.Title")),
            );
        let toggle = if self.open {
            "Portal.Crash.HideDetails"
        } else {
            "Portal.Crash.Details"
        };
        let start = theme::row()
            .debug_selector(|| "crash-footer-start".to_string())
            .flex_none()
            .gap_2()
            .child(
                div().debug_selector(|| "crash-toggle".to_string()).child(
                    Button::new("crash-toggle")
                        .ghost()
                        .label(tr(toggle))
                        .on_click(cx.listener(|this, _, window, cx| this.toggle_details(window, cx))),
                ),
            )
            .child(
                div().debug_selector(|| "crash-help".to_string()).child(
                    Button::new("crash-help")
                        .ghost()
                        .label(tr("Portal.Crash.Help"))
                        .on_click(cx.listener(|this, _, _, cx| this.get_help(cx))),
                ),
            );
        let end = theme::row()
            .debug_selector(|| "crash-footer-end".to_string())
            .flex_none()
            .gap_2()
            .child(
                div().debug_selector(|| "crash-close".to_string()).child(
                    Button::new("crash-close")
                        .label(tr("Watchdog.CloseButton"))
                        .on_click(|_, window, _| window.remove_window()),
                ),
            )
            .child(
                div().debug_selector(|| "crash-restart".to_string()).child(
                    Button::new("crash-restart")
                        .primary()
                        .label(tr("Portal.Crash.Restart"))
                        .on_click(cx.listener(|this, _, window, _| this.restart(window))),
                ),
            );
        let footer = theme::row()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(start)
            .child(div().flex_1())
            .child(end);
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(theme::title_bar().child(theme::title_text(tr("Watchdog.WindowTitle"))))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .p_6()
                    .gap_4()
                    .text_start()
                    .child(heading)
                    .child(div().text_sm().child(tr("Portal.Crash.Body")))
                    .child(
                        div()
                            .debug_selector(|| "crash-reporting".to_string())
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(tr(self.content.reporting_key())),
                    )
                    .when(self.open, |column| column.child(self.details_panel(cx)))
                    .child(div().flex_1())
                    .child(footer),
            )
    }
}

/// The options of the crash window: 520 px wide, not resizable by the user, centred, without focus when an automated check asks.
fn window_options(no_focus: bool, cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(DIALOG_WIDTH), px(CLOSED_HEIGHT)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: None,
        is_resizable: false,
        is_minimizable: false,
        focus: !no_focus,
        titlebar: Some(TitlebarOptions {
            title: Some(tr_plain("Watchdog.WindowTitle").into()),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}

/// Opens the crash window. The window opens asynchronously: the task resolves once it is open.
pub fn open_crash_window(
    content: DialogContent,
    actions: Actions,
    no_focus: bool,
    cx: &mut App,
) -> Task<anyhow::Result<(AnyWindowHandle, Entity<CrashDialog>)>> {
    let options = window_options(no_focus, cx);
    gpui_kit::open_window(options, cx, move |_, cx| cx.new(|_| CrashDialog::new(content, actions)))
}

/// Shows the native message box when the window was not opened. `show` is the call that draws it (the platform's in the process, a
/// recorder in a test); the result says whether it was shown.
pub fn native_fallback(opened: bool, show: impl FnOnce(&str, &str) -> bool) -> bool {
    if opened {
        return false;
    }
    let shown = show(&tr_plain("Watchdog.WindowTitle"), &tr_plain("Portal.Crash.Fallback"));
    tracing::warn!(
        shown,
        "the crash dialog could not be drawn, the native message box stands in"
    );
    shown
}

/// The theme mode the payload asks for: a mode the Portal had, else the OS theme.
const fn theme_mode(dark: Option<bool>) -> ThemeMode {
    match dark {
        Some(true) => ThemeMode::Dark,
        Some(false) => ThemeMode::Light,
        None => ThemeMode::System,
    }
}

/// Runs the GPUI application with the one window until it closes. `opened` becomes true once the window is open.
fn run_application(
    content: DialogContent,
    language: Language,
    source: Source,
    dark: Option<bool>,
    no_focus: bool,
    opened: Arc<AtomicBool>,
) {
    gpui_kit::application()
        .with_assets(crate::assets::PortalAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            i18n::apply_language(language, source, cx);
            theme::install(cx);
            theme::apply_initial(theme_mode(dark), cx);
            // The dialog is the whole process: when its window closes, the process ends.
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            let reporting = content.reporting;
            let task = open_crash_window(content, Actions::system(), no_focus, cx);
            cx.spawn(async move |cx| match task.await {
                Ok(_) => {
                    opened.store(true, Ordering::SeqCst);
                    tracing::info!(reporting = %if reporting { "on" } else { "off" }, "crash dialog shown");
                    sucrose_platform::error_sound();
                    if !no_focus {
                        cx.update(|cx| cx.activate(true));
                    }
                }
                Err(error) => {
                    tracing::error!(error = %crate::error_chain(&error), "cannot open the crash window");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}

/// The crash process: reads the payload from stdin, writes the report when it allows one, shows the dialog, and ends when it closes. It
/// never reads `Sucrose.json`, never connects to the service and installs no panic hook.
pub fn run(no_focus: bool) -> ExitCode {
    let payload = crash::read_payload(std::io::stdin().lock());
    let no_focus = no_focus || payload.no_focus;
    let (language, source) =
        i18n::start_language(payload.culture.as_deref(), sucrose_platform::current().os_ui_language());
    // The language of the texts before any window exists, so the native fallback speaks it too.
    rust_i18n::set_locale(language.locale());
    let saved = matches!(
        crash::save_report(
            &payload,
            sucrose_core::crash_report::report_dir().as_deref(),
            &crash::ReportEnvironment::read()
        ),
        Outcome::Saved(_)
    );
    let content = DialogContent::new(&payload, saved);
    let opened = Arc::new(AtomicBool::new(false));
    let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_application(
            content,
            language,
            source,
            payload.theme_dark,
            no_focus,
            Arc::clone(&opened),
        );
    }));
    if started.is_err() {
        tracing::error!("the crash dialog failed while it ran");
    }
    native_fallback(opened.load(Ordering::SeqCst), sucrose_platform::show_error_box);
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    // Not `use super::*`: the module's glob import of GPUI brings its `test` macro, which would shadow the built-in attribute.
    use gpui_kit::{Bounds, Entity, Pixels, TestAppContext, VisualTestContext, px, size};
    use sucrose_core::language::{Language, Source};

    use super::{
        Actions, CLOSED_HEIGHT, CrashDialog, DETAILS_MAX_HEIGHT, DIALOG_WIDTH, DialogContent, details_text, fenced,
        native_fallback,
    };
    use crate::{crash::CrashPayload, dialogs::urls, i18n};

    /// What the dialog asked its surroundings to do.
    #[derive(Default)]
    struct Calls {
        copied: Vec<String>,
        urls: Vec<String>,
        restarts: usize,
    }

    /// Actions that record, so a test never writes the maintainer's clipboard, opens a browser or starts a process.
    fn recording() -> (Actions, Rc<RefCell<Calls>>) {
        let calls = Rc::new(RefCell::new(Calls::default()));
        let actions = Actions {
            copy: Rc::new({
                let calls = Rc::clone(&calls);
                move |text, _| calls.borrow_mut().copied.push(text)
            }),
            open_url: Rc::new({
                let calls = Rc::clone(&calls);
                move |url, _| calls.borrow_mut().urls.push(url.to_owned())
            }),
            restart: Rc::new({
                let calls = Rc::clone(&calls);
                move || calls.borrow_mut().restarts += 1
            }),
        };
        (actions, calls)
    }

    fn payload() -> CrashPayload {
        CrashPayload {
            message: "it broke".to_owned(),
            location: "src/a.rs:1:2".to_owned(),
            backtrace: (0..60)
                .map(|n| format!("{n}: frame::name::{n}"))
                .collect::<Vec<_>>()
                .join("\n"),
            ..CrashPayload::default()
        }
    }

    fn apply(code: &str, cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            let language = Language::from_code(code).expect("one of the 25 languages");
            i18n::apply_language(language, Source::Settings, cx);
        });
    }

    /// The dialog for `payload` (its report `saved` or not) drawn in the language of `code` in a 520 x 340 window, with the record of
    /// what it asks its surroundings to do.
    fn drawn<'a>(
        code: &str,
        payload: &CrashPayload,
        saved: bool,
        cx: &'a mut TestAppContext,
    ) -> (Entity<CrashDialog>, &'a mut VisualTestContext, Rc<RefCell<Calls>>) {
        apply(code, cx);
        let content = DialogContent::new(payload, saved);
        let (actions, calls) = recording();
        let (dialog, window) = cx.add_window_view(move |_, _| CrashDialog::new(content, actions));
        window.simulate_resize(size(px(DIALOG_WIDTH), px(CLOSED_HEIGHT)));
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        (dialog, window, calls)
    }

    #[gpui_kit::test]
    fn crash_dialog_shows_the_reporting_line_for_on_and_off(cx: &mut TestAppContext) {
        for (saved, shown, hidden) in [
            (true, "Portal.Crash.ReportOn", "Portal.Crash.ReportOff"),
            (false, "Portal.Crash.ReportOff", "Portal.Crash.ReportOn"),
        ] {
            i18n::test_log::start();
            let (dialog, window, _calls) = drawn("EN", &payload(), saved, cx);
            let log = i18n::test_log::take();
            assert!(
                log.iter().any(|(key, _)| key == shown),
                "saved {saved}: {shown} is drawn"
            );
            // The window of the earlier round is drawn again with this one, so the other line is checked on the dialog itself.
            assert_eq!(
                dialog.read_with(window, |dialog, _| dialog.content.reporting_key()),
                shown,
                "saved {saved}: not {hidden}"
            );
            let text = log.iter().find(|(key, _)| key == shown).map(|(_, text)| text.as_str());
            assert_eq!(
                text,
                Some(if saved {
                    "A report with the error details was saved and will be sent to the Sucrose team. It holds no personal files."
                } else {
                    "Nothing was saved or sent, because error reporting is off."
                })
            );
        }
    }

    #[gpui_kit::test]
    fn crash_dialog_details_toggle_copy_and_the_empty_text(cx: &mut TestAppContext) {
        let (dialog, window, calls) = drawn("EN", &payload(), true, cx);
        assert!(
            window.debug_bounds("crash-details").is_none(),
            "the details start hidden"
        );
        dialog.update_in(window, |dialog, window, cx| dialog.toggle_details(window, cx));
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        let panel = window.debug_bounds("crash-details").expect("the panel shows");
        assert!(
            panel.size.height <= px(DETAILS_MAX_HEIGHT),
            "the panel is at most 160 px high: {panel:?}"
        );
        assert!(panel.size.width > px(300.), "{panel:?}");
        // Copy Details puts the whole text on the clipboard, with the legacy lines and the trace beyond what is visible.
        dialog.update_in(window, |dialog, _, cx| dialog.copy_details(cx));
        let copied = calls.borrow().copied.clone();
        assert_eq!(copied.len(), 1);
        assert!(
            copied[0].starts_with(
                "An unexpected error occurred:\nit broke\nsrc/a.rs:1:2\n\nStack Trace:\n0: frame::name::0"
            )
        );
        assert!(copied[0].ends_with("59: frame::name::59"));
        // Hide Details hides it again.
        dialog.update_in(window, |dialog, window, cx| dialog.toggle_details(window, cx));
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        assert!(window.debug_bounds("crash-details").is_none());
        // Get Help opens the wiki, and only through the recorder.
        dialog.update_in(window, |dialog, _, cx| dialog.get_help(cx));
        assert_eq!(calls.borrow().urls, [urls::DOCUMENTATION.to_owned()]);

        // A crash that left no details shows the empty line, and copies it.
        let (dialog, window, calls) = drawn("EN", &CrashPayload::default(), false, cx);
        assert_eq!(
            dialog.read_with(window, |dialog, _| dialog.content.details.clone()),
            None
        );
        dialog.update_in(window, |dialog, window, cx| dialog.toggle_details(window, cx));
        i18n::test_log::start();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        window.update(|window, _| window.refresh());
        dialog.update_in(window, |dialog, _, cx| dialog.copy_details(cx));
        assert_eq!(
            calls.borrow().copied,
            ["Unfortunately, error details could not be captured.".to_owned()]
        );
    }

    #[gpui_kit::test]
    fn crash_dialog_restart_asks_the_surroundings_once_and_closing_asks_for_nothing(cx: &mut TestAppContext) {
        let (dialog, window, calls) = drawn("EN", &payload(), false, cx);
        dialog.update_in(window, |dialog, window, _| dialog.restart(window));
        assert_eq!(calls.borrow().restarts, 1);
        assert!(calls.borrow().copied.is_empty() && calls.borrow().urls.is_empty());
    }

    #[test]
    fn the_details_text_has_the_legacy_lines_and_none_when_the_crash_left_nothing() {
        i18n::test_log::set_locale("en");
        assert_eq!(details_text(&CrashPayload::default()), None);
        let text = details_text(&CrashPayload {
            message: "boom".to_owned(),
            ..CrashPayload::default()
        });
        assert_eq!(text.as_deref(), Some("An unexpected error occurred:\nboom"));
        let both = details_text(&CrashPayload {
            message: "boom".to_owned(),
            backtrace: "0: a\n1: b".to_owned(),
            ..CrashPayload::default()
        });
        assert_eq!(
            both.as_deref(),
            Some("An unexpected error occurred:\nboom\n\nStack Trace:\n0: a\n1: b")
        );
    }

    #[test]
    fn the_fence_is_longer_than_any_backticks_in_the_text() {
        i18n::test_log::set_locale("en");
        assert!(fenced("plain").starts_with("```\n"));
        let text = fenced("a ````` b");
        assert!(text.starts_with("``````\n"), "{text}");
        assert!(text.ends_with("\n``````"), "{text}");
    }

    #[test]
    fn crash_the_native_fallback_shows_the_ui_spec_text_only_when_the_window_did_not_open() {
        i18n::test_log::set_locale("en");
        let mut shown = Vec::new();
        // The window opened: nothing else is shown.
        assert!(!native_fallback(true, |title, text| {
            shown.push((title.to_owned(), text.to_owned()));
            true
        }));
        assert!(shown.is_empty());
        // The window could not be drawn: the box shows the title and the fallback text.
        assert!(native_fallback(false, |title, text| {
            shown.push((title.to_owned(), text.to_owned()));
            true
        }));
        assert_eq!(
            shown,
            [(
                "Sucrose Watchdog".to_owned(),
                "Sucrose ran into an unexpected problem and had to close. If this keeps happening, install the latest Microsoft Visual C++ Redistributable and WebView2 Runtime, then open Sucrose again."
                    .to_owned()
            )]
        );
        // A box the OS could not show says so.
        assert!(!native_fallback(false, |_, _| false));
    }

    /// The bounds of the parts the mirroring test compares, in the dialog drawn in the language of `code`.
    fn parts(code: &str, cx: &mut TestAppContext) -> [Bounds<Pixels>; 8] {
        let (_dialog, window, _calls) = drawn(code, &payload(), true, cx);
        [
            "crash-icon",
            "crash-title",
            "crash-reporting",
            "crash-toggle",
            "crash-help",
            "crash-close",
            "crash-restart",
            "crash-footer-start",
        ]
        .map(|selector| {
            window
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("{code}: the dialog has {selector}"))
        })
    }

    #[gpui_kit::test]
    fn rtl_crash_dialog_mirrors(cx: &mut TestAppContext) {
        let middle = px(DIALOG_WIDTH / 2.);
        let [icon, title, line, toggle, help, close, restart, start] = parts("EN", cx);
        assert!(
            icon.right() <= title.left(),
            "English: the icon {icon:?} is left of the heading {title:?}"
        );
        assert!(icon.left() < middle, "English: the icon starts at the left");
        assert!(line.left() < middle, "English: the reporting line starts at the left");
        assert!(
            toggle.right() <= help.left(),
            "English: Show Details {toggle:?} is left of Get Help {help:?}"
        );
        assert!(
            close.right() <= restart.left(),
            "English: Close {close:?} is left of Restart {restart:?}"
        );
        assert!(start.left() < middle, "English: the start group is at the left");
        for code in ["AR", "HE"] {
            let [icon, title, line, toggle, help, close, restart, start] = parts(code, cx);
            assert!(
                title.right() <= icon.left(),
                "{code}: the heading {title:?} is left of the icon {icon:?}"
            );
            assert!(icon.right() > middle, "{code}: the icon starts at the right");
            assert!(
                line.right() > middle,
                "{code}: the reporting line starts at the right: {line:?}"
            );
            assert!(
                help.right() <= toggle.left(),
                "{code}: Get Help {help:?} is left of Show Details {toggle:?}"
            );
            assert!(
                restart.right() <= close.left(),
                "{code}: Restart {restart:?} is left of Close {close:?}"
            );
            assert!(
                start.right() > middle,
                "{code}: the start group is at the right: {start:?}"
            );
        }
    }
}
