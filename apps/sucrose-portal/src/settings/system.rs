//! The System page (UI-SPEC "System page (Round D)", SVC-07, SVC-08): Log Files with Create Log Bundle and Clear Logs, Clear Cache,
//! Clear Store (Clear Store Cache) and Clear Library. The Backup Settings and Reset Settings rows follow in 05-70.
//!
//! The page shows only what the service reported. While it is the page on screen it asks for the folder sizes every
//! [`SIZES_EVERY`] (the legacy timer) and stops when it is hidden. A clear asks its question first and sends its request
//! only from the button that names the action; Create Log Bundle asks the OS where to save the zip (off the UI thread) and sends
//! the path the person chose, which is never logged. While one action runs its button shows a Spinner and Working, and every other
//! button of the page is disabled.

use std::time::Duration;

use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::DialogFooter,
    skeleton::Skeleton,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::*;
use sucrose_ipc::portal::{
    PortalRequest, SystemActionView, SystemFailureView, SystemOutcomeView, SystemResultView, SystemSizesView,
};

use super::row::{ControlState, SettingRow, control_state};
use crate::{
    banner,
    dialogs::{
        DIALOG_WIDTH, body, footer,
        review::{export_start_folder, size_text},
    },
    i18n::{tr, tr_with},
    ipc::ServiceLink,
    theme::{own_direction, text_tooltip},
    toast,
};

/// How often the page asks for the folder sizes while it is shown (the legacy timer of the System page).
pub const SIZES_EVERY: Duration = Duration::from_secs(3);

/// The smallest width of a button of the page (UI-SPEC System page).
const BUTTON_MIN_WIDTH: f32 = 160.0;

/// One thing the page can ask the service to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Create Log Bundle: a zip of the logs and the settings at a path the person chose.
    LogBundle,
    /// Clear Logs.
    ClearLogs,
    /// Clear Cache.
    ClearCache,
    /// Clear Store Cache.
    ClearStore,
    /// Clear Library.
    ClearLibrary,
}

impl Action {
    /// The action the service's answer names; the actions of 05-70 (backup, restore, reset) are not this page's yet.
    pub fn from_view(view: SystemActionView) -> Option<Self> {
        match view {
            SystemActionView::LogBundle => Some(Self::LogBundle),
            SystemActionView::ClearLogs => Some(Self::ClearLogs),
            SystemActionView::ClearCache => Some(Self::ClearCache),
            SystemActionView::ClearStore => Some(Self::ClearStore),
            SystemActionView::ClearLibrary => Some(Self::ClearLibrary),
            SystemActionView::Backup | SystemActionView::Restore | SystemActionView::Reset => None,
        }
    }

    /// The legacy key of the button (reworded for the Rust page: it names what the button does).
    fn label_key(self) -> &'static str {
        match self {
            Self::LogBundle => "Portal.SystemSettingPage.LogTemporary.Create",
            Self::ClearLogs => "Portal.SystemSettingPage.LogTemporary.Delete",
            Self::ClearCache => "Portal.SystemSettingPage.CacheTemporary.Start",
            Self::ClearStore => "Portal.SystemSettingPage.StoreTemporary.Start",
            Self::ClearLibrary => "Portal.SystemSettingPage.LibraryTemporary.Start",
        }
    }

    /// The mark of the button, for the view tests.
    fn id(self) -> &'static str {
        match self {
            Self::LogBundle => "system-log-bundle",
            Self::ClearLogs => "system-log-clear",
            Self::ClearCache => "system-cache-clear",
            Self::ClearStore => "system-store-clear",
            Self::ClearLibrary => "system-library-clear",
        }
    }

    /// The marks of the two buttons of the question of a clear.
    fn question_ids(self) -> (&'static str, &'static str) {
        match self {
            Self::LogBundle => ("system-log-bundle-confirm", "system-log-bundle-keep"),
            Self::ClearLogs => ("system-log-confirm", "system-log-keep"),
            Self::ClearCache => ("system-cache-confirm", "system-cache-keep"),
            Self::ClearStore => ("system-store-confirm", "system-store-keep"),
            Self::ClearLibrary => ("system-library-confirm", "system-library-keep"),
        }
    }

    /// The request of a clear; the log bundle needs a path and is built where the path is chosen.
    fn request(self) -> Option<PortalRequest> {
        match self {
            Self::LogBundle => None,
            Self::ClearLogs => Some(PortalRequest::ClearLogs),
            Self::ClearCache => Some(PortalRequest::ClearCache),
            Self::ClearStore => Some(PortalRequest::ClearStore),
            Self::ClearLibrary => Some(PortalRequest::ClearLibrary),
        }
    }

    /// How much the clear would remove now: the bytes (the clearable log bytes for Clear Logs, the same plan Clear Logs deletes) or,
    /// for Clear Library, the number of themes. The log bundle always has something to bundle.
    pub fn amount(self, sizes: &SystemSizesView) -> u64 {
        match self {
            Self::LogBundle => 1,
            Self::ClearLogs => sizes.log_clearable_bytes,
            Self::ClearCache => sizes.cache_bytes,
            Self::ClearStore => sizes.store_bytes,
            Self::ClearLibrary => u64::from(sizes.library_themes),
        }
    }
}

/// One row of the page: its legacy title and description, the key of what the hint calls the space ("log files"), the bytes
/// the hint shows and the buttons.
struct RowSpec {
    title: &'static str,
    description: &'static str,
    thing: &'static str,
    bytes: fn(&SystemSizesView) -> u64,
    actions: &'static [Action],
}

/// The rows in the legacy order.
const ROWS: [RowSpec; 4] = [
    RowSpec {
        title: "Portal.SystemSettingPage.LogTemporary",
        description: "Portal.SystemSettingPage.LogTemporary.Description",
        thing: "Portal.SystemSettingPage.Size.Log",
        bytes: |sizes| sizes.log_bytes,
        actions: &[Action::LogBundle, Action::ClearLogs],
    },
    RowSpec {
        title: "Portal.SystemSettingPage.CacheTemporary",
        description: "Portal.SystemSettingPage.CacheTemporary.Description",
        thing: "Portal.SystemSettingPage.Size.Cache",
        bytes: |sizes| sizes.cache_bytes,
        actions: &[Action::ClearCache],
    },
    RowSpec {
        title: "Portal.SystemSettingPage.StoreTemporary",
        description: "Portal.SystemSettingPage.StoreTemporary.Description",
        thing: "Portal.SystemSettingPage.Size.Store",
        bytes: |sizes| sizes.store_bytes,
        actions: &[Action::ClearStore],
    },
    RowSpec {
        title: "Portal.SystemSettingPage.LibraryTemporary",
        description: "Portal.SystemSettingPage.LibraryTemporary.Description",
        thing: "Portal.SystemSettingPage.Size.Library",
        bytes: |sizes| sizes.library_bytes,
        actions: &[Action::ClearLibrary],
    },
];

/// The title, the body lines and the keep label of the question of a clear, for the sizes the page last measured.
struct Question {
    title: SharedString,
    body: Vec<SharedString>,
    confirm: SharedString,
    keep: SharedString,
    destructive: bool,
}

/// The question of a clear (UI-SPEC "System page"): what it removes, what stays and what happens to the wallpapers.
fn question(action: Action, sizes: &SystemSizesView) -> Option<Question> {
    let size = |bytes: u64| size_text(bytes);
    let confirm = tr(action.label_key());
    Some(match action {
        Action::LogBundle => return None,
        Action::ClearLogs => Question {
            title: tr("Portal.SystemSettingPage.LogTemporary.Confirm.Title"),
            body: vec![tr_with(
                "Portal.SystemSettingPage.LogTemporary.Confirm.Body",
                &[("size", &size(sizes.log_clearable_bytes))],
            )],
            confirm,
            keep: tr("Portal.SystemSettingPage.LogTemporary.Confirm.Keep"),
            destructive: false,
        },
        Action::ClearCache => Question {
            title: tr("Portal.SystemSettingPage.CacheTemporary.Confirm.Title"),
            body: vec![tr_with(
                "Portal.SystemSettingPage.CacheTemporary.Confirm.Body",
                &[("size", &size(sizes.cache_bytes))],
            )],
            confirm,
            keep: tr("Portal.SystemSettingPage.CacheTemporary.Confirm.Keep"),
            destructive: false,
        },
        Action::ClearStore => Question {
            title: tr("Portal.SystemSettingPage.StoreTemporary.Confirm.Title"),
            body: vec![tr_with(
                "Portal.SystemSettingPage.StoreTemporary.Confirm.Body",
                &[("size", &size(sizes.store_bytes))],
            )],
            confirm,
            keep: tr("Portal.SystemSettingPage.StoreTemporary.Confirm.Keep"),
            destructive: false,
        },
        Action::ClearLibrary => {
            let bin = super::bin_name();
            Question {
                title: tr("Portal.SystemSettingPage.LibraryTemporary.Confirm.Title"),
                body: vec![
                    tr_with(
                        "Portal.SystemSettingPage.LibraryTemporary.Confirm.Body",
                        &[("bin", &bin)],
                    ),
                    tr_with(
                        "Portal.SystemSettingPage.ClearLibrary.Count",
                        &[("count", &sizes.library_themes.to_string())],
                    ),
                ],
                confirm,
                keep: tr("Portal.SystemSettingPage.LibraryTemporary.Confirm.Keep"),
                destructive: true,
            }
        }
    })
}

/// The System settings page.
pub struct SystemPage {
    link: ServiceLink,
    connected: bool,
    /// The service reported the settings (Welcome): before it the rows show skeletons.
    loaded: bool,
    /// The sizes of the last measurement; none until the first one arrives.
    sizes: Option<SystemSizesView>,
    /// The action the service works on now (its request was sent and not yet answered).
    running: Option<Action>,
    /// The OS save dialog of Create Log Bundle is open.
    asking: bool,
    /// The page is the one on screen.
    shown: bool,
    /// The 3 s size requests; present only while the page is shown.
    poll: Option<Task<()>>,
}

impl SystemPage {
    /// A page that shows skeletons until the service reports the settings.
    pub fn new(link: ServiceLink, _cx: &mut Context<Self>) -> Self {
        Self {
            link,
            connected: false,
            loaded: false,
            sizes: None,
            running: None,
            asking: false,
            shown: false,
            poll: None,
        }
    }

    /// Whether the service is connected. A page that is shown asks for the sizes as soon as it can.
    pub fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
        if self.connected == connected {
            return;
        }
        self.connected = connected;
        if connected {
            self.ask_sizes();
        } else {
            // A job in flight ends with the link: no answer comes any more.
            self.running = None;
        }
        cx.notify();
    }

    /// The service reported every setting (Welcome): the rows leave their skeletons.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.loaded = true;
        cx.notify();
    }

    /// The language changed: the page keeps no translated text of its own, so it only draws again.
    pub fn rebuild_labels(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    /// Whether the page is the one on screen. It asks for the sizes now and every [`SIZES_EVERY`] while it is, and stops when it is
    /// not (T-05-146).
    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.shown == shown {
            return;
        }
        self.shown = shown;
        if shown {
            self.ask_sizes();
            self.poll = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(SIZES_EVERY).await;
                    if this.update(cx, |page, _| page.ask_sizes()).is_err() {
                        break;
                    }
                }
            }));
        } else {
            self.poll = None;
        }
        cx.notify();
    }

    /// Asks the service for the folder sizes (only while it is connected).
    fn ask_sizes(&self) {
        if self.connected {
            self.link.send(PortalRequest::GetSystemSizes);
        }
    }

    /// The service measured the folders.
    pub fn on_sizes(&mut self, sizes: SystemSizesView, cx: &mut Context<Self>) {
        self.sizes = Some(sizes);
        cx.notify();
    }

    fn state(&self) -> ControlState {
        control_state(self.loaded, self.connected)
    }

    /// Whether the button of `action` can be pressed now: nothing else runs, the service is there and (for a clear) there is
    /// something to clear. Before the first measurement a clear has nothing to ask about.
    fn can_press(&self, action: Action) -> bool {
        self.state() == ControlState::Enabled && self.running.is_none() && !self.asking && self.has_something(action)
    }

    fn has_something(&self, action: Action) -> bool {
        action == Action::LogBundle || self.sizes.as_ref().is_some_and(|sizes| action.amount(sizes) > 0)
    }

    /// A button was pressed: Create Log Bundle asks for the path, a clear asks its question.
    fn press(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_press(action) {
            return;
        }
        if action == Action::LogBundle {
            self.choose_bundle_path(window, cx);
        } else if let Some(sizes) = self.sizes
            && let Some(question) = question(action, &sizes)
        {
            open_question(action, question, cx.weak_entity(), window, cx);
        }
    }

    /// Sends the request of a clear whose question was answered with its own button.
    fn start(&mut self, action: Action, cx: &mut Context<Self>) {
        if self.running.is_some() || self.state() != ControlState::Enabled {
            return;
        }
        if let Some(request) = action.request() {
            self.link.send(request);
            self.running = Some(action);
            cx.notify();
        }
    }

    /// Asks the OS where to save the log bundle, off the UI thread, and sends the path it gets. The path is the person's own choice
    /// and is never logged.
    fn choose_bundle_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.asking = true;
        cx.notify();
        let name = sucrose_platform::local_stamp(std::time::SystemTime::now())
            .map_or_else(|| "sucrose_log.zip".to_owned(), banner::bundle_file_name);
        let this = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let picked = cx
                    .update(|_, cx| {
                        let start = export_start_folder(&sucrose_platform::current().known_folders());
                        cx.prompt_for_new_path(&start, Some(&name))
                    })
                    .ok();
                let chosen = match picked {
                    Some(picked) => picked.await.ok().and_then(Result::ok).flatten(),
                    None => None,
                };
                let text = match chosen.map(|path| path.into_os_string().into_string()) {
                    Some(Ok(text)) => Some(text),
                    Some(Err(_)) => {
                        tracing::info!("the chosen log bundle path is not text, nothing was saved");
                        None
                    }
                    None => None,
                };
                cx.update(|_, cx| {
                    this.update(cx, |page, cx| page.bundle_path_chosen(text, cx)).ok();
                })
                .ok();
            })
            .detach();
    }

    /// The save dialog ended: a chosen path is sent, a cancelled dialog sends nothing.
    fn bundle_path_chosen(&mut self, path: Option<String>, cx: &mut Context<Self>) {
        self.asking = false;
        if let Some(path) = path
            && self.state() == ControlState::Enabled
            && self.running.is_none()
        {
            self.link.send(banner::bundle_request(path));
            self.running = Some(Action::LogBundle);
        }
        cx.notify();
    }

    /// A system job ended: the page leaves its Working state and says how it ended. The log bundle also arrives when the tray or a
    /// banner made it, so its toast shows whatever started it.
    pub fn on_result(&mut self, result: &SystemResultView, window: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = Action::from_view(result.action) else {
            return;
        };
        if self.running == Some(action) {
            self.running = None;
        }
        match &result.outcome {
            SystemOutcomeView::Done { bytes, path } => {
                let size = size_text(*bytes);
                let text = match action {
                    Action::LogBundle => tr_with(
                        "Portal.SystemSettingPage.Done.Bundle",
                        &[("path", &own_direction(path.as_deref().unwrap_or_default()))],
                    ),
                    Action::ClearLogs => tr_with("Portal.SystemSettingPage.Done.Logs", &[("size", &size)]),
                    Action::ClearCache => tr_with("Portal.SystemSettingPage.Done.Cache", &[("size", &size)]),
                    Action::ClearStore => tr_with("Portal.SystemSettingPage.Done.Store", &[("size", &size)]),
                    Action::ClearLibrary => tr("Portal.SystemSettingPage.Done.Library"),
                };
                toast::show_info(text, window, cx);
                // The hints follow the clear without waiting for the next tick.
                if self.shown {
                    self.ask_sizes();
                }
            }
            SystemOutcomeView::Failed(SystemFailureView::Access) if action == Action::LogBundle => {
                open_access_warning(cx.weak_entity(), window, cx);
            }
            SystemOutcomeView::Failed(failure) => {
                let reason = match failure {
                    SystemFailureView::Access => tr("Portal.SystemSettingPage.Failed.Access"),
                    SystemFailureView::Busy => tr("Portal.SystemSettingPage.Failed.Busy"),
                    SystemFailureView::Other | SystemFailureView::Newer | SystemFailureView::Unusable(_) => {
                        tr("Portal.SystemSettingPage.Failed.Other")
                    }
                };
                toast::show_error(
                    tr_with(
                        "Portal.SystemSettingPage.Failed",
                        &[("action", &tr(action.label_key())), ("reason", &reason)],
                    ),
                    window,
                    cx,
                );
            }
        }
        cx.notify();
    }

    /// One button of a row: its label, or a Spinner and Working while its action runs. It is off while another action runs, while
    /// the OS dialog is open, while the service is unreachable and, for a clear with nothing to clear, with that as its tooltip.
    fn button(&self, action: Action, cx: &mut Context<Self>) -> AnyElement {
        let id = action.id();
        let running = self.running == Some(action);
        let nothing = self.sizes.is_some() && !self.has_something(action);
        let off = !self.can_press(action);
        let theme = cx.theme();
        let mut button = Button::new(id)
            .debug_selector(move || id.to_owned())
            .outline()
            .min_w(px(BUTTON_MIN_WIDTH))
            .disabled(off && !running)
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.press(action, window, cx)));
        button = if running {
            button.child(
                crate::theme::row()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().with_size(px(16.)).color(theme.primary))
                    .child(div().child(tr("Portal.SystemSettingPage.Working"))),
            )
        } else {
            button.label(tr(action.label_key()))
        };
        if nothing && !running {
            div()
                .id(format!("{id}-box"))
                .debug_selector(move || format!("{id}-box"))
                .tooltip(text_tooltip(tr("Portal.SystemSettingPage.NothingToClear")))
                .child(button)
                .into_any_element()
        } else {
            div().child(button).into_any_element()
        }
    }

    /// The hint of a row: the space the folder uses, or a skeleton until the first measurement.
    fn hint(&self, spec: &RowSpec, cx: &App) -> AnyElement {
        let id = spec.title;
        match &self.sizes {
            Some(sizes) => div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .debug_selector(move || format!("hint:{id}"))
                .child(tr_with(
                    "Portal.SystemSettingPage.Size",
                    &[("thing", &tr(spec.thing)), ("size", &size_text((spec.bytes)(sizes)))],
                ))
                .into_any_element(),
            None => div()
                .debug_selector(move || format!("hint-skeleton:{id}"))
                .child(Skeleton::new().w(px(240.)).h(px(14.)).rounded(px(4.)))
                .into_any_element(),
        }
    }

    fn row(&self, spec: &RowSpec, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let mut row = SettingRow::new(tr(spec.title), Some(tr(spec.description)))
            .footer(self.hint(spec, cx))
            .state(self.state());
        if spec.actions.contains(&Action::LogBundle) {
            row = row.footer(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(tr("Portal.SystemSettingPage.BundleHint")),
            );
        }
        let buttons: Vec<AnyElement> = spec.actions.iter().map(|action| self.button(*action, cx)).collect();
        row.footer(
            crate::theme::row()
                .w_full()
                .flex_wrap()
                .gap_2()
                .justify_flex_end()
                .children(buttons),
        )
        .build(cx)
    }
}

impl Render for SystemPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<AnyElement> = ROWS.iter().map(|spec| self.row(spec, cx)).collect();
        super::column(
            "settings-system",
            vec![v_flex().w_full().gap_2().children(rows).into_any_element()],
        )
    }
}

/// The question of a clear. Its own button is the one way to the request; Keep, Escape and a click outside send nothing, and the
/// focus starts on Keep, so a stray Enter keeps everything (T-05-145).
fn open_question(action: Action, question: Question, page: WeakEntity<SystemPage>, window: &mut Window, cx: &mut App) {
    let (confirm_id, keep_id) = action.question_ids();
    let keep_focus = cx.focus_handle();
    let confirm_focus = cx.focus_handle();
    let focus_pending = std::rc::Rc::new(std::cell::Cell::new(true));
    window.open_dialog(cx, move |dialog, window, _cx| {
        // The focus moves once, to the keep button, in the frame after the dialog's first (docs/GPUI.md).
        if focus_pending.replace(false) {
            let keep_focus = keep_focus.clone();
            window.on_next_frame(move |window, cx| window.focus(&keep_focus, cx));
        }
        let (button_page, enter_page, enter_on) = (page.clone(), page.clone(), confirm_focus.clone());
        let lines: Vec<AnyElement> = question
            .body
            .iter()
            .map(|line| div().text_sm().child(line.clone()).into_any_element())
            .collect();
        let confirm = Button::new(confirm_id)
            .debug_selector(move || confirm_id.to_owned())
            .label(question.confirm.clone())
            .track_focus(&confirm_focus)
            .on_click(move |_, window, cx| {
                window.close_dialog(cx);
                button_page.update(cx, |page, cx| page.start(action, cx)).ok();
            });
        let confirm = if question.destructive {
            confirm.danger()
        } else {
            confirm.primary()
        };
        dialog
            .title(question.title.clone())
            .w(px(DIALOG_WIDTH))
            .child(body(window, lines))
            // Enter confirms only while the action's own button holds the focus; in every other case it keeps everything.
            .on_ok(move |_, window, cx| {
                let confirmed = enter_on.is_focused(window);
                window.close_dialog(cx);
                if confirmed {
                    enter_page.update(cx, |page, cx| page.start(action, cx)).ok();
                }
                false
            })
            .footer(footer_of(
                Button::new(keep_id)
                    .debug_selector(move || keep_id.to_owned())
                    .outline()
                    .label(question.keep.clone())
                    .track_focus(&keep_focus)
                    .on_click(|_, window, cx| window.close_dialog(cx)),
                confirm,
            ))
    });
}

/// The footer of a question: Keep, then the action at the right edge.
fn footer_of(keep: Button, confirm: Button) -> DialogFooter {
    footer().child(keep).child(confirm)
}

/// The Access warning (legacy `Access.*`): the log bundle could not be written where the person chose. Its one button
/// opens the save dialog again.
fn open_access_warning(page: WeakEntity<SystemPage>, window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, window, _cx| {
        let page = page.clone();
        dialog
            .title(tr("Portal.SystemSettingPage.Access.Title"))
            .w(px(DIALOG_WIDTH))
            .child(body(
                window,
                [div()
                    .text_sm()
                    .child(tr("Portal.SystemSettingPage.Access.Message"))
                    .into_any_element()],
            ))
            .footer(
                footer().child(
                    Button::new("system-access-choose")
                        .debug_selector(|| "system-access-choose".to_owned())
                        .primary()
                        .label(tr("Portal.SystemSettingPage.Access.Close"))
                        .on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            page.update(cx, |page, cx| page.press(Action::LogBundle, window, cx))
                                .ok();
                        }),
                ),
            )
    });
}

/// The legacy keys of the rows this page shows, in the order of its rows (`rows::SETTING_ROWS`is checked against it). Backup Settings and Reset
/// Settings follow in 05-70.
#[cfg(test)]
pub const KEYS: &[&str] = &[
    "Portal.SystemSettingPage.LogTemporary",
    "Portal.SystemSettingPage.CacheTemporary",
    "Portal.SystemSettingPage.StoreTemporary",
    "Portal.SystemSettingPage.LibraryTemporary",
];

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc, time::Duration};

    use crossbeam_channel::Receiver;
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::{AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext};
    use sucrose_ipc::portal::{
        PortalRequest, SystemActionView, SystemFailureView, SystemOutcomeView, SystemResultView, SystemSizesView,
    };

    use super::{Action, SIZES_EVERY, SystemPage};
    use crate::{i18n::test_log, ipc::ServiceLink};

    /// What the first measurement of a test says: every folder has something in it.
    fn sizes() -> SystemSizesView {
        SystemSizesView {
            log_bytes: 3000,
            log_clearable_bytes: 2048,
            cache_bytes: 5 * 1024 * 1024,
            store_bytes: 1024 * 1024,
            library_bytes: 10 * 1024 * 1024,
            library_themes: 7,
        }
    }

    /// The page, its window, and the requests it sends.
    type Fixture<'a> = (Entity<SystemPage>, &'a mut VisualTestContext, Receiver<PortalRequest>);

    /// The page on a recording link in a window with a Root (toasts and dialogs need one), loaded on a connected link when
    /// `connected`. The requests of the setup are read.
    fn fixture(cx: &mut TestAppContext, connected: bool) -> Fixture<'_> {
        cx.update(gpui_kit::init);
        let (link, queue) = ServiceLink::recording();
        let slot: Rc<RefCell<Option<Entity<SystemPage>>>> = Rc::default();
        let handed = slot.clone();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let page = cx.new(|cx| SystemPage::new(link, cx));
            *handed.borrow_mut() = Some(page.clone());
            gpui_kit::base::Root::new(page, window, cx)
        });
        let page = slot.borrow().clone().expect("the page was built with the window");
        page.update_in(window, |page, _, cx| {
            page.set_connected(connected, cx);
            page.load(cx);
        });
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        let _ = queue.try_iter().count();
        (page, window, queue)
    }

    /// The same, with the first measurement already reported.
    fn measured(cx: &mut TestAppContext, with: SystemSizesView) -> Fixture<'_> {
        let (page, window, queue) = fixture(cx, true);
        page.update_in(window, |page, _, cx| page.on_sizes(with, cx));
        draw(window);
        (page, window, queue)
    }

    fn draw(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// Presses the element marked `name`in its middle (a press in the GPUI test window never reaches the OS).
    fn press(window: &mut VisualTestContext, name: &'static str) {
        let at = window
            .debug_bounds(name)
            .unwrap_or_else(|| panic!("no element marked {name}"))
            .center();
        window.simulate_click(at, Modifiers::none());
        draw(window);
    }

    /// Lets a dialog open or close: its animation and the focus that moves in the frame after the first.
    fn settle(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        window.run_until_parked();
    }

    fn dialog_open(window: &mut VisualTestContext) -> bool {
        window.update(|window, cx| window.has_active_dialog(cx))
    }

    fn toasts(window: &mut VisualTestContext) -> usize {
        window.update(|window, cx| window.notifications(cx).len())
    }

    fn requests(queue: &Receiver<PortalRequest>) -> Vec<PortalRequest> {
        queue.try_iter().collect()
    }

    fn done(action: SystemActionView, bytes: u64, path: Option<&str>) -> SystemResultView {
        SystemResultView {
            action,
            outcome: SystemOutcomeView::Done {
                bytes,
                path: path.map(str::to_owned),
            },
        }
    }

    fn failed(action: SystemActionView, failure: SystemFailureView) -> SystemResultView {
        SystemResultView {
            action,
            outcome: SystemOutcomeView::Failed(failure),
        }
    }

    fn answer(page: &Entity<SystemPage>, window: &mut VisualTestContext, result: &SystemResultView) {
        page.update_in(window, |page, window, cx| page.on_result(result, window, cx));
        settle(window);
    }

    #[gpui_kit::test]
    fn system_log_row_creates_a_bundle_through_the_save_dialog_and_clears_after_its_question(cx: &mut TestAppContext) {
        let (page, window, queue) = measured(cx, sizes());
        assert!(!window.did_prompt_for_new_path(), "nothing is asked before the click");

        // Create Log Bundle opens the save dialog and sends the path the person chose, nothing before.
        press(window, "system-log-bundle");
        assert!(window.did_prompt_for_new_path(), "the save dialog was asked for");
        assert!(requests(&queue).is_empty(), "asking sends nothing");
        let chosen = std::env::temp_dir().join(format!("sucrose-log-bundle-{}.zip", std::process::id()));
        let answer_path = chosen.clone();
        window.simulate_new_path_selection(move |_| Some(answer_path.clone()));
        draw(window);
        assert_eq!(
            requests(&queue),
            [PortalRequest::CreateLogBundle {
                path: chosen.to_string_lossy().into_owned()
            }]
        );
        assert!(!chosen.exists(), "the dialog writes nothing: the service does");
        assert_eq!(page.read_with(window, |page, _| page.running), Some(Action::LogBundle));
        answer(&page, window, &done(SystemActionView::LogBundle, 10, Some("x")));

        // A cancelled dialog sends nothing and leaves the page free.
        press(window, "system-log-bundle");
        window.simulate_new_path_selection(|_| None);
        draw(window);
        assert!(requests(&queue).is_empty());
        assert_eq!(page.read_with(window, |page, _| page.running), None);

        // Clear Logs asks first, with the size of what it deletes now; Keep Logs sends nothing, Clear Logs sends the request.
        test_log::start();
        press(window, "system-log-clear");
        settle(window);
        assert!(dialog_open(window), "the question is open");
        assert!(requests(&queue).is_empty(), "asking sends nothing");
        let drawn = test_log::take();
        assert!(
            drawn.iter().any(
                |(key, text)| key == "Portal.SystemSettingPage.LogTemporary.Confirm.Body" && text.contains("2.0 KB")
            ),
            "the question names the clearable bytes: {drawn:?}"
        );
        press(window, "system-log-keep");
        settle(window);
        assert!(!dialog_open(window));
        assert!(requests(&queue).is_empty());
        press(window, "system-log-clear");
        settle(window);
        press(window, "system-log-confirm");
        settle(window);
        assert_eq!(requests(&queue), [PortalRequest::ClearLogs]);
    }

    #[gpui_kit::test]
    fn system_clear_rows_ask_first_and_send_their_request(cx: &mut TestAppContext) {
        let (page, window, queue) = measured(cx, sizes());
        for (action, view, request, ids) in [
            (
                Action::ClearCache,
                SystemActionView::ClearCache,
                PortalRequest::ClearCache,
                ("system-cache-clear", "system-cache-confirm", "system-cache-keep"),
            ),
            (
                Action::ClearStore,
                SystemActionView::ClearStore,
                PortalRequest::ClearStore,
                ("system-store-clear", "system-store-confirm", "system-store-keep"),
            ),
            (
                Action::ClearLibrary,
                SystemActionView::ClearLibrary,
                PortalRequest::ClearLibrary,
                ("system-library-clear", "system-library-confirm", "system-library-keep"),
            ),
        ] {
            let (button, confirm, keep) = ids;
            // The question first; Keep, Escape and an Enter nobody aimed at the action send nothing.
            test_log::start();
            press(window, button);
            settle(window);
            assert!(dialog_open(window), "{action:?}: the question is open");
            assert!(requests(&queue).is_empty(), "{action:?}: asking sends nothing");
            if action == Action::ClearLibrary {
                let drawn = test_log::take();
                assert!(
                    drawn.iter().any(|(_, text)| text == "Themes in your library: 7"),
                    "the question names the count: {drawn:?}"
                );
            }
            press(window, keep);
            settle(window);
            assert!(!dialog_open(window), "{action:?}: Keep closes it");
            assert!(requests(&queue).is_empty());
            press(window, button);
            settle(window);
            window.simulate_keystrokes("escape");
            settle(window);
            assert!(!dialog_open(window), "{action:?}: Escape closes it");
            assert!(requests(&queue).is_empty());
            press(window, button);
            settle(window);
            window.simulate_keystrokes("enter");
            settle(window);
            assert!(
                requests(&queue).is_empty(),
                "{action:?}: the focus starts on Keep, so Enter keeps"
            );
            assert!(!dialog_open(window));

            // Only the action's own button sends the request.
            press(window, button);
            settle(window);
            press(window, confirm);
            settle(window);
            assert_eq!(requests(&queue), [request], "{action:?}");
            assert_eq!(page.read_with(window, |page, _| page.running), Some(action));
            answer(&page, window, &done(view, 1, None));
            assert_eq!(page.read_with(window, |page, _| page.running), None);
            let _ = requests(&queue);
        }
    }

    #[gpui_kit::test]
    fn system_sizes_are_asked_every_3_seconds_only_while_the_page_is_visible(cx: &mut TestAppContext) {
        assert_eq!(SIZES_EVERY, Duration::from_secs(3));
        let (page, window, queue) = fixture(cx, true);

        // Hidden: nothing is asked, however long it takes.
        window.executor().advance_clock(SIZES_EVERY * 4);
        window.run_until_parked();
        assert!(requests(&queue).is_empty(), "a page that is not shown asks nothing");

        // Shown: once at once, then every 3 s.
        page.update_in(window, |page, _, cx| page.set_shown(true, cx));
        window.run_until_parked();
        assert_eq!(requests(&queue), [PortalRequest::GetSystemSizes]);
        for tick in 1..=3 {
            window.executor().advance_clock(SIZES_EVERY);
            window.run_until_parked();
            assert_eq!(requests(&queue), [PortalRequest::GetSystemSizes], "tick {tick}");
        }
        window.executor().advance_clock(SIZES_EVERY / 2);
        window.run_until_parked();
        assert!(requests(&queue).is_empty(), "nothing between two ticks");

        // Hidden again: the requests stop.
        page.update_in(window, |page, _, cx| page.set_shown(false, cx));
        window.executor().advance_clock(SIZES_EVERY * 4);
        window.run_until_parked();
        assert!(requests(&queue).is_empty(), "a hidden page stops asking");

        // Shown while the service is away: nothing is sent, and the first request goes out when the link is back.
        page.update_in(window, |page, _, cx| {
            page.set_connected(false, cx);
            page.set_shown(true, cx);
        });
        window.executor().advance_clock(SIZES_EVERY * 2);
        window.run_until_parked();
        assert!(requests(&queue).is_empty(), "no connection, no request");
        page.update_in(window, |page, _, cx| page.set_connected(true, cx));
        window.run_until_parked();
        assert_eq!(requests(&queue), [PortalRequest::GetSystemSizes]);
    }

    #[gpui_kit::test]
    fn system_a_zero_size_disables_the_clear_with_nothing_to_clear(cx: &mut TestAppContext) {
        // Before the first measurement the hints are skeletons and no clear has anything to ask about.
        let (page, window, queue) = fixture(cx, true);
        assert!(
            window
                .debug_bounds("hint-skeleton:Portal.SystemSettingPage.CacheTemporary")
                .is_some()
        );
        assert!(
            window
                .debug_bounds("hint:Portal.SystemSettingPage.CacheTemporary")
                .is_none()
        );
        press(window, "system-cache-clear");
        settle(window);
        assert!(!dialog_open(window), "no question without a measurement");

        // A measurement of nothing: every clear is off and says why, the log bundle stays.
        page.update_in(window, |page, _, cx| page.on_sizes(SystemSizesView::default(), cx));
        draw(window);
        assert!(
            window
                .debug_bounds("hint-skeleton:Portal.SystemSettingPage.CacheTemporary")
                .is_none()
        );
        assert!(
            window
                .debug_bounds("hint:Portal.SystemSettingPage.CacheTemporary")
                .is_some()
        );
        for (button, boxed) in [
            ("system-log-clear", "system-log-clear-box"),
            ("system-cache-clear", "system-cache-clear-box"),
            ("system-store-clear", "system-store-clear-box"),
            ("system-library-clear", "system-library-clear-box"),
        ] {
            assert!(
                window.debug_bounds(boxed).is_some(),
                "{button} is wrapped in the tooltip box"
            );
            press(window, button);
            settle(window);
            assert!(!dialog_open(window), "{button}: nothing to clear, no question");
        }
        assert!(requests(&queue).is_empty());
        // The tooltip of the disabled clear.
        let at = window.debug_bounds("system-cache-clear-box").expect("the box").center();
        test_log::start();
        window.simulate_mouse_move(at, None, Modifiers::none());
        window.executor().advance_clock(Duration::from_secs(2));
        draw(window);
        window.executor().advance_clock(Duration::from_secs(2));
        draw(window);
        let drawn = test_log::take();
        assert!(
            drawn
                .iter()
                .any(|(key, text)| key == "tooltip" && text == "Nothing to clear."),
            "the tooltip says why: {drawn:?}"
        );
        press(window, "system-log-bundle");
        assert!(
            window.did_prompt_for_new_path(),
            "Create Log Bundle never waits for a size"
        );

        // Library: bytes without a theme is still nothing to clear (Clear Library moves themes), and a theme enables it.
        window.simulate_new_path_selection(|_| None);
        draw(window);
        page.update_in(window, |page, _, cx| {
            page.on_sizes(
                SystemSizesView {
                    library_bytes: 4096,
                    ..SystemSizesView::default()
                },
                cx,
            );
        });
        draw(window);
        press(window, "system-library-clear");
        settle(window);
        assert!(!dialog_open(window));
        page.update_in(window, |page, _, cx| {
            page.on_sizes(
                SystemSizesView {
                    library_themes: 1,
                    ..SystemSizesView::default()
                },
                cx,
            );
        });
        draw(window);
        press(window, "system-library-clear");
        settle(window);
        assert!(dialog_open(window), "one theme is something to clear");
    }

    #[gpui_kit::test]
    fn system_a_running_action_shows_working_and_disables_the_other_buttons(cx: &mut TestAppContext) {
        let (page, window, queue) = measured(cx, sizes());
        press(window, "system-cache-clear");
        settle(window);
        press(window, "system-cache-confirm");
        settle(window);
        assert_eq!(requests(&queue), [PortalRequest::ClearCache]);

        // Its button shows Working, and no other button of the page does anything.
        test_log::start();
        draw(window);
        let drawn = test_log::take();
        assert!(
            drawn
                .iter()
                .any(|(key, text)| key == "Portal.SystemSettingPage.Working" && text == "Working…"),
            "the running button says Working: {drawn:?}"
        );
        for button in [
            "system-log-clear",
            "system-store-clear",
            "system-library-clear",
            "system-cache-clear",
        ] {
            press(window, button);
            settle(window);
            assert!(!dialog_open(window), "{button}: another action runs");
        }
        press(window, "system-log-bundle");
        assert!(!window.did_prompt_for_new_path(), "Create Log Bundle waits too");
        assert!(
            requests(&queue).is_empty(),
            "nothing else is sent while the action runs"
        );

        // The answer frees the page.
        answer(&page, window, &done(SystemActionView::ClearCache, 5, None));
        press(window, "system-store-clear");
        settle(window);
        assert!(dialog_open(window), "free again");
    }

    #[gpui_kit::test]
    fn system_results_show_the_done_and_failed_toasts(cx: &mut TestAppContext) {
        let (page, window, queue) = measured(cx, sizes());
        let texts_of = |result: SystemResultView, page: &Entity<SystemPage>, window: &mut VisualTestContext| {
            test_log::start();
            answer(page, window, &result);
            test_log::take()
        };
        let has = |drawn: &[(String, String)], text: &str| drawn.iter().any(|(_, shown)| shown == text);

        let drawn = texts_of(done(SystemActionView::ClearCache, 2048, None), &page, window);
        assert!(has(&drawn, "Cache cleared. 2.0 KB freed."), "{drawn:?}");
        assert_eq!(toasts(window), 1);
        let drawn = texts_of(done(SystemActionView::ClearStore, 0, None), &page, window);
        assert!(has(&drawn, "Store cache cleared. 0 B freed."), "{drawn:?}");
        let drawn = texts_of(done(SystemActionView::ClearLibrary, 7, None), &page, window);
        assert!(has(&drawn, "Library cleared."), "{drawn:?}");
        let drawn = texts_of(done(SystemActionView::ClearLogs, 1024, None), &page, window);
        assert!(has(&drawn, "Logs cleared. 1.0 KB freed."), "{drawn:?}");
        let drawn = texts_of(
            done(SystemActionView::LogBundle, 9, Some("C:/Saved/bundle.zip")),
            &page,
            window,
        );
        assert!(
            drawn
                .iter()
                .any(|(_, text)| text.starts_with("The log bundle was saved to ")
                    && text.contains("C:/Saved/bundle.zip")),
            "{drawn:?}"
        );
        assert_eq!(
            toasts(window),
            crate::toast::MAX_TOASTS,
            "five toasts, at most {} stay stacked",
            crate::toast::MAX_TOASTS
        );

        // A failure names the action and the reason and asks to try again.
        let drawn = texts_of(
            failed(SystemActionView::ClearCache, SystemFailureView::Busy),
            &page,
            window,
        );
        assert!(
            has(
                &drawn,
                "Clear Cache didn't finish. Sucrose is busy with something else. Try again."
            ),
            "{drawn:?}"
        );
        let drawn = texts_of(
            failed(SystemActionView::ClearLibrary, SystemFailureView::Other),
            &page,
            window,
        );
        assert!(
            has(&drawn, "Clear Library didn't finish. Something went wrong. Try again."),
            "{drawn:?}"
        );
        assert_eq!(toasts(window), crate::toast::MAX_TOASTS);

        // A folder the person cannot write opens the Access warning, whose button asks for another place.
        let _ = requests(&queue);
        answer(
            &page,
            window,
            &failed(SystemActionView::LogBundle, SystemFailureView::Access),
        );
        assert!(dialog_open(window), "the Access warning is open");
        assert!(!window.did_prompt_for_new_path());
        press(window, "system-access-choose");
        settle(window);
        assert!(
            window.did_prompt_for_new_path(),
            "Choose Another Folder asks for a place again"
        );
        assert!(requests(&queue).is_empty(), "the warning sends nothing itself");

        // The answers of the 05-70 actions are not this page's.
        for result in [
            done(SystemActionView::Backup, 1, Some("x")),
            failed(SystemActionView::Restore, SystemFailureView::Newer),
            failed(SystemActionView::Reset, SystemFailureView::Busy),
        ] {
            let drawn = texts_of(result, &page, window);
            assert!(
                drawn
                    .iter()
                    .all(|(key, _)| !key.starts_with("Portal.SystemSettingPage.Done")
                        && !key.starts_with("Portal.SystemSettingPage.Failed")),
                "05-70's answers say nothing here: {drawn:?}"
            );
        }
    }

    #[gpui_kit::test]
    fn rtl_system_page_mirrors(cx: &mut TestAppContext) {
        use sucrose_core::language::{Language, Source};
        for (code, rtl) in [("EN", false), ("DE", false), ("AR", true), ("HE", true)] {
            cx.update(gpui_kit::init);
            cx.update(|cx| {
                let language = Language::from_code(code).expect("one of the 25 languages");
                crate::i18n::apply_language(language, Source::Settings, cx);
            });
            let (link, _queue) = ServiceLink::recording();
            let (page, window) = cx.add_window_view(move |_, cx| SystemPage::new(link, cx));
            window.simulate_resize(gpui_kit::size(gpui_kit::px(1000.), gpui_kit::px(900.)));
            page.update_in(window, |page, _, cx| {
                page.set_connected(true, cx);
                page.load(cx);
                page.on_sizes(sizes(), cx);
            });
            draw(window);
            // The buttons sit at the end edge of their row: the left half in a right-to-left layout, the right half otherwise,
            // and the pair keeps its order from the start edge (Create Log Bundle, then Clear Logs).
            for name in [
                "system-log-bundle",
                "system-log-clear",
                "system-cache-clear",
                "system-library-clear",
            ] {
                let button = window.debug_bounds(name).unwrap_or_else(|| panic!("{code}: no {name}"));
                assert_eq!(button.center().x < gpui_kit::px(500.), rtl, "{code}: {name} {button:?}");
                assert!(
                    f32::from(button.size.width) >= super::BUTTON_MIN_WIDTH - 0.5,
                    "{code}: {name} is at least 160 px wide: {button:?}"
                );
            }
            let (bundle, clear) = (
                window.debug_bounds("system-log-bundle").expect("bundle"),
                window.debug_bounds("system-log-clear").expect("clear"),
            );
            if rtl {
                assert!(
                    clear.right() <= bundle.left() + gpui_kit::px(0.5),
                    "{code}: {bundle:?} {clear:?}"
                );
            } else {
                assert!(
                    bundle.right() <= clear.left() + gpui_kit::px(0.5),
                    "{code}: {bundle:?} {clear:?}"
                );
            }
            let gap = if rtl {
                bundle.left() - clear.right()
            } else {
                clear.left() - bundle.right()
            };
            assert!(
                (f32::from(gap) - 8.0).abs() < 1.0 || f32::from(gap) >= 8.0,
                "{code}: 8 px between the pair: {gap:?}"
            );
            // Nothing leaves the window sideways, in German or in a mirrored language.
            for name in ["setting-row", "system-library-clear", "system-log-bundle"] {
                let bounds = window.debug_bounds(name).expect("drawn");
                assert!(
                    bounds.left() >= gpui_kit::px(0.) && bounds.right() <= gpui_kit::px(1000.),
                    "{code}: {name} {bounds:?}"
                );
            }
        }
        cx.update(|cx| {
            use sucrose_core::language::{Language, Source};
            crate::i18n::apply_language(Language::from_code("EN").expect("English"), Source::Settings, cx);
        });
    }
}
