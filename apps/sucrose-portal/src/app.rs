//! The Portal's root entity: the connection to the service, what the service reported, and the window layout.

use std::time::Duration;

pub mod editor;

use gpui_kit::component::{ActiveTheme, WindowExt as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::settings::{Backdrop, EngineType, InputType, ThemeMode};
use sucrose_ipc::portal::{
    EngineReportView, FallbackCauseView, NoticesView, PermissionCause, PermissionsView, PortalEvent, PortalRequest,
    PortalSettings, RuntimeState, SettingChange,
};

use sucrose_ipc::portal::UseOutcome;
use sucrose_platform::SettingsPane;

use crate::{
    background::BackgroundImage,
    banner,
    close::close_portal,
    dialogs::{
        consent, create,
        display::DisplayPreferences,
        edit, import,
        install::{self, open_install_dialog},
        report,
        review::export_start_folder,
        tray_hint::{self, TrayHint, should_hint},
        update,
    },
    drawing,
    header::{Header, HeaderEvent, HeaderPage},
    i18n::{self, tr, tr_count_with, tr_with},
    ipc::{ConnectionState, LinkEvent, ServiceLink, next_state},
    library::{ChangeLocation, Customize, LibraryView, ScanFinished, bin_name},
    settings::{
        Mode, SettingsTab,
        arguments::saved_list,
        general::GeneralPage,
        other::OtherPage,
        performance::PerformancePage,
        personal::PersonalPage,
        row::NoteButton,
        system::SystemPage,
        wallpaper::{WallpaperPage, engine_install_action, engine_label_key},
    },
    status_bar::StatusBar,
    store::StoreView,
    theme, toast,
};

/// The page of the library mode that the window shows: the theme library or the theme store. Settings are a mode of their
/// own ([`Mode`]); coming back from them shows the page that was left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopPage {
    /// The theme library.
    Library,
    /// The theme store (STOR-02, STOR-03).
    Store,
}

/// The adapters the service listed (`PortalRequest::GetAdapters`), kept for the Performance page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdapterLists {
    /// The graphics adapters of the machine.
    pub graphics: Vec<String>,
    /// The network interfaces of the machine.
    pub network: Vec<String>,
    /// The graphics adapter the Graphic rule measures.
    pub graphic_selected: String,
    /// The network adapter the Network rule measures.
    pub network_selected: String,
}

/// The button "Grant Accessibility for precise detection" of the three pages that carry it (D-13): macOS's own question
/// is raised once in a run of the Portal.
#[derive(Debug, Default)]
struct AccessibilityPress {
    asked: bool,
}

impl AccessibilityPress {
    /// Whether this press asks macOS through the service: the first one while the service is connected. Every other
    /// press opens the pane; one without the service does not count as the first.
    fn asks(&mut self, connected: bool) -> bool {
        let asks = connected && !self.asked;
        self.asked |= asks;
        asks
    }
}

/// Whether the keyboard is part of the Interaction Method `method`.
fn has_keyboard(method: InputType) -> bool {
    matches!(method, InputType::OnlyKeyboard | InputType::MouseKeyboard)
}

/// The Portal window's content. Later plans add the pages as children.
#[allow(
    dead_code,
    reason = "the library and settings pages of the following plans read these fields"
)]
pub struct PortalApp {
    /// Where the connection to the service stands.
    pub state: ConnectionState,
    /// The settings the service reported (Welcome and Changed); never read from a file (D-11).
    pub settings: Option<PortalSettings>,
    /// What the service is doing.
    pub runtime: Option<RuntimeState>,
    /// What the service detected about the engines; the Wallpaper settings page and the cards read it.
    pub engines: Option<EngineReportView>,
    /// The adapters the service listed last; empty until the Performance page asks.
    pub adapters: AdapterLists,
    /// The engines whose fallback toast was raised in this run (UI-SPEC E3: once per run per engine).
    announced_fallbacks: Vec<EngineType>,
    /// What the window shows: the library or a settings page.
    pub mode: Mode,
    /// Sends requests to the service.
    pub link: ServiceLink,
    /// Which page of the library mode is shown: the library or the store.
    pub page: TopPage,
    /// The library page.
    pub library: Entity<LibraryView>,
    /// The store page; it reads the cache the service fills and sends nothing to the network.
    pub store: Entity<StoreView>,
    /// The header row: the Library tab and the search box, or the settings tabs.
    pub header: Entity<Header>,
    /// What the Display Preferences dialog shows; the header's button opens the dialog over it.
    pub display: Entity<DisplayPreferences>,
    /// The General settings page.
    pub general: Entity<GeneralPage>,
    /// The Personal settings page.
    pub personal: Entity<PersonalPage>,
    /// The Performance settings page.
    pub performance: Entity<PerformancePage>,
    /// The Wallpaper settings page.
    pub wallpaper: Entity<WallpaperPage>,
    /// The System settings page (the log bundle and the clears).
    pub system: Entity<SystemPage>,
    /// The Other settings page.
    pub other: Entity<OtherPage>,
    /// The status bar at the bottom: build, memory of the Sucrose processes, quote and copyright.
    pub status_bar: Entity<StatusBar>,
    /// The task that awaits the link's events; dropped with the app.
    _events: Task<()>,
    /// Watches the keyboard for Ctrl+F and for Escape in the settings, which work wherever the focus is.
    _keys: Subscription,
    /// Records, before the key is dispatched, whether Escape found a dialog open in the main window.
    _key_intercept: Subscription,
    /// The last Escape in the main window found a dialog open. The observer of the keystroke runs after the dialog's own
    /// Cancel closed it, so the answer has to be taken before the key is dispatched.
    escape_met_dialog: bool,
    /// Follows the gear, Back and the settings tabs of the header.
    _header_events: Subscription,
    /// Follows the Library and Store tabs of the header.
    _page_events: Subscription,
    /// Follows the library's Change Library Location buttons.
    _library_events: Subscription,
    /// Follows the OS light/dark setting while the theme mode is System.
    _appearance: Subscription,
    /// The window became active: the permissions and the startup state behind a permission note are read again.
    _activation: Subscription,
    /// Whether this OS can show a window backdrop (read once at start; D-22).
    window_backdrop: bool,
    /// The appearance this view last set on the window; None until the first apply. GPUI's Window has no public getter
    /// for it.
    applied_appearance: Option<WindowBackgroundAppearance>,
    /// The background image layer, below the page tint.
    pub background: Entity<BackgroundImage>,
    /// The tray hint was shown during this window's life; closing again closes at once.
    tray_hint_shown: bool,
    /// The notices the service keeps (SVC-05, D-31): the banners under the connection banner draw them.
    notices: NoticesView,
    /// What the service told the OS has not allowed (06-61). `None` until it told on this connection, which is how
    /// Windows and Linux stay: they ask a person for none of it.
    permissions: Option<PermissionsView>,
    /// Dismiss Notice of the permission banner was pressed; the next theme that starts shows it again.
    audio_banner_dismissed: bool,
    /// The one button about Accessibility of the three pages that carry it.
    accessibility: AccessibilityPress,
    /// Follows the buttons of the permission notes of those pages.
    _note_events: [Subscription; 3],
    /// The save dialog of Create Log Bundle is open: one at a time.
    bundle_dialog_open: bool,
    /// Close of the tray hint was pressed: the window closes when the service answers, or after [`HINT_WRITE_WAIT`].
    closing_after_hint: bool,
    /// Closes the window when the service does not answer; dropped with the app.
    _hint_timer: Option<Task<()>>,
    /// Follows the Customize icons of the library cards.
    _customize_events: Subscription,
    /// The folder the measurement-only switch (`SUCROSE_MEASURE_EDITOR`) opens the editor for once the service has
    /// answered; read once at start, never a command line flag.
    measure_editor: Option<String>,
    /// The theme folder a tray Customize asked the editor for while the library was still being scanned: the editor opens
    /// for it when the scan ends, so it is headed by the theme's title and not by the folder name.
    pending_editor: Option<String>,
    /// Follows the end of a library scan, for [`Self::pending_editor`].
    _scan_events: Subscription,
    /// Open System Settings on the Library's page of a refused folder.
    _pane_events: Subscription,
    /// The main window was opened hidden (the tray started this Portal for Customize Wallpaper) and the user has not seen
    /// it yet; [`Self::show_main_window`] ends that. Mirrors [`UnseenWindow`], which the quit rule reads.
    hidden: bool,
    /// An editor request of the tray arrived: the fallback of [`EDITOR_REQUEST_WAIT`] then keeps the window hidden.
    editor_requested: bool,
    /// Shows the hidden window when no editor request comes; dropped with the app.
    _editor_wait: Option<Task<()>>,
}

/// Set while the Portal window was opened hidden and has not been shown: the handle of that window. A global because the
/// app-level close handler in `main` has only the `App`; absent means the window is shown, as it is for every normal
/// Portal.
struct UnseenWindow(AnyWindowHandle);

impl Global for UnseenWindow {}

/// Whether the Portal ends now, asked each time a window has closed: no window is left, or only the editor is left, or the
/// Portal window was opened hidden for the tray's Customize Wallpaper, never shown, and its editor has closed. The hidden
/// window is never removed (close.rs), so the last case is the one where nothing else is open but that window.
#[must_use]
pub fn should_quit(cx: &App) -> bool {
    if cx.windows().is_empty() || editor::only_editor_left(cx) {
        return true;
    }
    let Some(UnseenWindow(main)) = cx.try_global::<UnseenWindow>() else {
        return false;
    };
    let alone = cx.windows().iter().all(|window| window.window_id() == main.window_id());
    if alone {
        tracing::info!("the editor closed and the Portal window was never shown, ending the Portal");
    }
    alone
}

/// How long a Portal whose window was opened hidden waits for the tray's editor request before it shows the window: the
/// service writes the held request right after the Welcome, so 5 s from the window's creation covers a slow first
/// connection. A request that comes later still opens the editor, next to the shown main window.
const EDITOR_REQUEST_WAIT: Duration = Duration::from_secs(5);

/// How long the window waits for the service to confirm that the hint is off before it closes anyway.
const HINT_WRITE_WAIT: Duration = Duration::from_secs(1);

/// The environment variable that names a theme folder the editor opens for by itself, for the spike of plan 48 and the
/// measurement of plan 56. It is read once at start and is not a command line flag.
const MEASURE_EDITOR_ENV: &str = "SUCROSE_MEASURE_EDITOR";

impl PortalApp {
    /// Builds the app, applies `early` (the events that were ready before the window opened) and starts awaiting the
    /// link's events on the GPUI thread. `hidden` says the window was opened hidden (`--editor-only`, on an OS that can):
    /// it stays so until a request shows it.
    #[allow(
        clippy::too_many_arguments,
        reason = "the window's start state is one more fact main has to hand over"
    )]
    pub fn new(
        page: sucrose_ipc::portal::PortalPage,
        link: ServiceLink,
        window_backdrop: bool,
        hidden: bool,
        early: Vec<LinkEvent>,
        events: async_channel::Receiver<LinkEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if hidden {
            // Before the early events are applied: they can ask for the window.
            cx.set_global(UnseenWindow(window.window_handle()));
        }
        let task = cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this
                    .update_in(cx, |this, window, cx| this.on_link_event(event, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        let library = cx.new({
            let link = link.clone();
            |cx| LibraryView::new(link, window, cx)
        });
        let mode = Mode::from_page(page);
        let store = cx.new({
            let link = link.clone();
            // The cache folder is the one the service fills; without a data folder the page reads nothing and shows Unknown.
            let layout = sucrose_store::CacheLayout::new(&sucrose_core::paths::cache_dir().unwrap_or_default());
            |cx| StoreView::new(link, layout, window, cx)
        });
        let display = cx.new({
            let library = library.clone();
            let link = link.clone();
            |cx| DisplayPreferences::new(link, library, cx)
        });
        let header = cx.new({
            let library = library.clone();
            let store = store.clone();
            let display = display.clone();
            let link = link.clone();
            |cx| Header::new(library, store, display, link, mode, window, cx)
        });
        let personal = cx.new({
            let link = link.clone();
            |cx| PersonalPage::new(link, window, cx)
        });
        let performance = cx.new({
            let link = link.clone();
            |cx| PerformancePage::new(link, window, cx)
        });
        let wallpaper = cx.new({
            let link = link.clone();
            |cx| WallpaperPage::new(link, window, cx)
        });
        let system = cx.new({
            let link = link.clone();
            |cx| SystemPage::new(link, cx)
        });
        // A Portal opened on the System page starts its size requests once it can ask.
        system.update(cx, |page, cx| {
            page.set_shown(mode == Mode::Settings(SettingsTab::System), cx)
        });
        let other = cx.new({
            let link = link.clone();
            |cx| OtherPage::new(link, window, cx)
        });
        let library_events = cx.subscribe_in(&library, window, |this, _, _: &ChangeLocation, window, cx| {
            this.set_mode(Mode::Settings(SettingsTab::General), window, cx);
        });
        // The page of a library folder macOS keeps from Sucrose opens a pane, as the permission notes do.
        let pane_events = cx.subscribe(&library, |this: &mut Self, _, button: &NoteButton, cx| {
            this.on_note_button(*button, cx);
        });
        let customize_events = cx.subscribe_in(&library, window, |this, _, event: &Customize, window, cx| {
            this.open_editor(&event.0, false, window, cx);
        });
        let scan_events = cx.subscribe_in(&library, window, |this, _, _: &ScanFinished, window, cx| {
            // A library that cannot be read ends its scan too: the editor then shows the folder name.
            if let Some(folder) = this.pending_editor.take() {
                this.open_editor(&folder, true, window, cx);
            }
        });
        let header_events = cx.subscribe_in(&header, window, |this, _, event: &HeaderEvent, window, cx| {
            this.set_mode(event.0, window, cx);
        });
        let page_events = cx.subscribe_in(&header, window, |this, _, event: &HeaderPage, window, cx| {
            this.set_page(event.0, window, cx);
        });
        // Ctrl+F (Cmd+F on macOS) puts the cursor in the search box from anywhere in the window.
        // The observers see the keys of every window of the app (the properties editor, the Update window, ...); only the
        // main window's own keys belong here.
        let main = window.window_handle();
        let view = cx.weak_entity();
        let key_intercept = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() == main && event.keystroke.key == "escape" {
                let dialog = window.has_active_dialog(cx);
                view.update(cx, |this, _| this.escape_met_dialog = dialog).ok();
            }
        });
        let keys = cx.observe_keystrokes(move |this, event, window, cx| {
            if window.window_handle() != main {
                return;
            }
            if event.keystroke.modifiers.secondary(cx) && event.keystroke.key == "f" {
                this.header.update(cx, |header, cx| header.focus_search(window, cx));
            }
            // Escape leaves the settings unless a field or a dialog has the keyboard (UI-SPEC Interaction: Settings navigation).
            // A dialog that this very Escape closed counts: the observer runs after the dialog's Cancel.
            if event.keystroke.key == "escape"
                && this.mode.is_settings()
                && !this.escape_met_dialog
                && !window.has_active_dialog(cx)
                && !this.field_focused(window, cx)
            {
                this.set_mode(this.mode.back(), window, cx);
            }
        });
        // The OS theme changed: only the System mode follows it; no polling.
        let appearance = theme::follow_os(
            window,
            cx,
            |this: &Self| this.theme_mode() == ThemeMode::System,
            |this, window, cx| this.apply_theme(window, cx),
        );
        // Back from System Settings. Once the service has told the permissions (macOS alone), every activation asks it for
        // a new look (ReadPermissions), on whichever page and whether or not a cause holds: a permission taken back, or a
        // question still open, is no cause yet. While the General page shows the note about Allow in the Background, the
        // startup state is read again too (RefreshStartup). Nothing else is sent, and nothing polls (D-19, D-008).
        let activation = cx.observe_window_activation(window, |this: &mut Self, window, cx| {
            if !window.is_window_active() {
                return;
            }
            if this.permissions.is_some() {
                this.link.send(PortalRequest::ReadPermissions);
            }
            if this.mode == Mode::Settings(SettingsTab::General) {
                this.general.update(cx, |page, cx| page.on_window_active(cx));
            }
        });
        let background = cx.new(|cx| BackgroundImage::new(window, cx));
        // Read once, like the backdrop flag: where this OS has no Task Scheduler, or no Priority startup, the option of
        // that mode says so (D-002).
        let capabilities = sucrose_platform::current().capabilities();
        let (scheduler_startup, priority_startup) = (capabilities.scheduler_startup, capabilities.priority_startup);
        let general = cx.new({
            let link = link.clone();
            let background = background.clone();
            |cx| {
                GeneralPage::new(
                    link,
                    window_backdrop,
                    scheduler_startup,
                    priority_startup,
                    background,
                    window,
                    cx,
                )
            }
        });
        let status_bar = cx.new(|_| StatusBar::new());
        let note_events = [
            cx.subscribe(&general, |this: &mut Self, _, button: &NoteButton, cx| {
                this.on_note_button(*button, cx);
            }),
            cx.subscribe(&wallpaper, |this: &mut Self, _, button: &NoteButton, cx| {
                this.on_note_button(*button, cx);
            }),
            cx.subscribe(&performance, |this: &mut Self, _, button: &NoteButton, cx| {
                this.on_note_button(*button, cx);
            }),
        ];
        let mut app = Self {
            state: ConnectionState::Connecting,
            settings: None,
            runtime: None,
            engines: None,
            adapters: AdapterLists::default(),
            announced_fallbacks: Vec::new(),
            mode,
            link,
            page: TopPage::Library,
            library,
            store,
            header,
            display,
            general,
            personal,
            performance,
            wallpaper,
            system,
            other,
            status_bar,
            _events: task,
            _keys: keys,
            _key_intercept: key_intercept,
            escape_met_dialog: false,
            _header_events: header_events,
            _page_events: page_events,
            _library_events: library_events,
            _appearance: appearance,
            _activation: activation,
            window_backdrop,
            applied_appearance: None,
            background,
            tray_hint_shown: false,
            notices: NoticesView::default(),
            permissions: None,
            audio_banner_dismissed: false,
            accessibility: AccessibilityPress::default(),
            _note_events: note_events,
            bundle_dialog_open: false,
            closing_after_hint: false,
            _hint_timer: None,
            _customize_events: customize_events,
            measure_editor: std::env::var(MEASURE_EDITOR_ENV)
                .ok()
                .filter(|folder| !folder.is_empty()),
            pending_editor: None,
            _scan_events: scan_events,
            _pane_events: pane_events,
            hidden,
            editor_requested: false,
            _editor_wait: None,
        };
        if hidden {
            app._editor_wait = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(EDITOR_REQUEST_WAIT).await;
                this.update_in(cx, |this, window, cx| {
                    if !this.editor_requested {
                        this.show_main_window("no request", window, cx);
                    }
                })
                .ok();
            }));
        }
        // The first close with the hint on explains the tray (UI-05); every other close goes through. The answer is always
        // false: the Portal closes its window itself (close.rs).
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let close = this
                .update(cx, |app, cx| app.on_close_requested(window, cx))
                .unwrap_or(true);
            if close {
                close_portal(window, cx);
            }
            false
        });
        for event in early {
            app.on_link_event(event, window, cx);
        }
        app
    }

    /// Opens the properties editor for `folder` (or shows the folder in the open one) next to the taskbar of the monitor
    /// that holds this window. With `raise` the editor comes to the front whichever window is the active one: a choice in
    /// the tray menu; otherwise only when this window is.
    pub fn open_editor(&mut self, folder: &str, raise: bool, window: &mut Window, cx: &mut Context<Self>) {
        let title = self
            .library
            .read(cx)
            .title_of(folder)
            .unwrap_or_else(|| folder.to_owned());
        editor::open_editor(folder, &title, &self.link, raise, !self.hidden, window, cx);
    }

    /// Shows the main window of a Portal that was opened hidden, for `reason`; does nothing for a window that is shown.
    /// Activating the window applies the bounds it was opened with and shows it (docs/GPUI.md), at the cost of taking the
    /// foreground, which every reason is the user's own action for.
    fn show_main_window(&mut self, reason: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.hidden {
            return;
        }
        self.hidden = false;
        cx.remove_global::<UnseenWindow>();
        tracing::info!(reason, "the Portal window is shown");
        window.activate_window();
        // A Portal the tray started hidden did not ask the data question; the user sees the window now.
        cx.defer_in(window, |this, window, cx| this.ask_for_consent(window, cx));
        cx.notify();
    }

    /// Opens the consent window when the service reported no answer and this window is one the user sees (D-42). Nothing
    /// is asked twice while the window is open; a window closed without an answer is asked again at the next start.
    fn ask_for_consent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else { return };
        if consent::should_ask(settings, self.hidden) {
            consent::open_consent(self.link.clone(), window, cx);
        }
    }

    /// Customize Wallpaper of the tray for the monitor `monitor`: the same editor the card and Display Preferences open.
    /// The theme comes from this Portal's own view of what the monitors show; nothing the event carries is a path. A
    /// monitor that shows no theme here gives the "no properties" toast.
    ///
    /// The editor takes the theme's title from the library. A Portal the tray started for the click has only begun to
    /// scan it, so the editor then opens when the scan ends ([`ScanFinished`]), also when the library cannot be read.
    fn on_tray_customize(&mut self, monitor: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(folder) = theme_on(self.runtime.as_ref(), monitor) {
            if self.library.read(cx).scanned() {
                tracing::info!("the tray asked for the properties editor");
                self.open_editor(&folder, true, window, cx);
            } else {
                tracing::info!("the tray asked for the properties editor, it opens when the library is scanned");
                self.pending_editor = Some(folder);
            }
        } else {
            tracing::info!("the tray asked for the properties editor of a monitor that shows no theme");
            // An invisible Portal with nothing to show would stay; the window tells the user why there is no editor.
            self.show_main_window("no theme", window, cx);
            toast::show_error(tr("Property.Empty.Body"), window, cx);
        }
    }

    /// Shows `mode`. Leaving the library stops its hover preview; the library itself (page, scroll position, search text)
    /// is not rebuilt, so Back finds it as it was.
    pub fn set_mode(&mut self, mode: Mode, _window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        if mode.is_settings() && !self.mode.is_settings() {
            self.library.update(cx, |library, cx| library.suspend(cx));
        }
        self.mode = mode;
        self.sync_store(cx);
        // The System page asks for its sizes every 3 s only while it is the page on screen.
        self.system.update(cx, |page, cx| {
            page.set_shown(mode == Mode::Settings(SettingsTab::System), cx)
        });
        self.header.update(cx, |header, cx| header.set_mode(mode, cx));
        // The General page reads the start entries each time it opens (D-08).
        if mode == Mode::Settings(SettingsTab::General) {
            self.general.update(cx, |page, cx| page.on_opened(cx));
        }
        // The Wallpaper page looks at the engines again each time it opens, so an installed engine shows as installed.
        if mode == Mode::Settings(SettingsTab::Wallpaper) {
            self.wallpaper.read(cx).on_opened(cx);
        }
        // The Performance page asks for the adapters of the machine each time it opens.
        if mode == Mode::Settings(SettingsTab::Performance) {
            self.link.send(PortalRequest::GetAdapters);
        }
        cx.notify();
    }

    /// Shows `page` of the library mode (the Library and Store tabs). Leaving the library stops its hover preview; the store
    /// asks the service for its index when it is chosen and lets go of its covers when it is left.
    pub fn set_page(&mut self, page: TopPage, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == page {
            return;
        }
        if page == TopPage::Store {
            self.library.update(cx, |library, cx| library.suspend(cx));
        }
        self.page = page;
        self.header.update(cx, |header, cx| header.set_page(page, window, cx));
        self.sync_store(cx);
        cx.notify();
    }

    /// Tells the store page whether it is the page on screen: the store tab of the library mode, not a settings page.
    fn sync_store(&mut self, cx: &mut Context<Self>) {
        let shown = self.mode == Mode::Library && self.page == TopPage::Store;
        self.store.update(cx, |store, cx| store.set_shown(shown, cx));
    }

    /// Whether the cursor is in a field of the settings page that is shown.
    fn field_focused(&self, window: &Window, cx: &App) -> bool {
        match self.mode {
            Mode::Settings(SettingsTab::Personal) => self.personal.read(cx).field_focused(window, cx),
            Mode::Settings(SettingsTab::General) => self.general.read(cx).field_focused(window, cx),
            Mode::Settings(SettingsTab::Performance) => self.performance.read(cx).field_focused(window, cx),
            Mode::Settings(SettingsTab::Wallpaper) => self.wallpaper.read(cx).field_focused(window, cx),
            // The System page has no field: Escape always goes back.
            Mode::Settings(SettingsTab::System) => false,
            Mode::Settings(SettingsTab::Other) => self.other.read(cx).field_focused(window, cx),
            Mode::Library => false,
        }
    }

    /// The window is about to close: false while the tray hint takes the close (it closes the window itself).
    fn on_close_requested(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let hint_on = self.settings.as_ref().is_some_and(|settings| settings.hint_tray_icon);
        let tray_visible = self.runtime.as_ref().is_some_and(|runtime| runtime.tray_visible);
        if !should_hint(hint_on, tray_visible, self.tray_hint_shown) {
            return true;
        }
        self.tray_hint_shown = true;
        let app = cx.weak_entity();
        let link = self.link.clone();
        let hint = cx.new(|cx| {
            TrayHint::new(
                link,
                move |window, cx| {
                    app.update(cx, |app, cx| app.finish_tray_hint(window, cx)).ok();
                },
                cx,
            )
        });
        tray_hint::open(hint, window, cx);
        cx.notify();
        false
    }

    /// Close of the tray hint was pressed (it has sent the change to the service): the window closes once the service has
    /// answered, or after a second whatever happens (a refused write shows the hint again next time).
    fn finish_tray_hint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.closing_after_hint = true;
        self._hint_timer = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(HINT_WRITE_WAIT).await;
            this.update_in(cx, |_, window, cx| close_portal(window, cx)).ok();
        }));
    }

    /// The stored theme mode; System until the service has reported the settings.
    fn theme_mode(&self) -> ThemeMode {
        self.settings
            .as_ref()
            .map_or(ThemeMode::System, |settings| settings.theme_mode)
    }

    /// Makes the language that `stored` (the service's `General.Culture`, `None` for the OS language) names the language of
    /// the Portal, when it is not already. Returns `false` when that language cannot be applied; the one shown stays and
    /// the select shows it.
    fn on_language_changed(&mut self, stored: Option<&str>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (language, source) = i18n::start_language(stored, sucrose_platform::current().os_ui_language());
        let applicable = if language == i18n::applied_language(cx) {
            true
        } else if i18n::language_available(language) {
            i18n::apply_language(language, source, cx);
            self.rebuild_labels(window, cx);
            true
        } else {
            tracing::warn!(
                code = language.locale(),
                "the language has no texts; the previous one stays"
            );
            false
        };
        // The editor looks the texts of a theme file up by the stored code, and that code can change while the language
        // of the Portal stays (none stored, then the code of the OS language): the editor gets it on every path.
        editor::on_language_changed(stored, cx);
        let shown = i18n::applied_language(cx);
        self.general
            .update(cx, |page, cx| page.show_language(shown, window, cx));
        applicable
    }

    /// Builds again every text that a page or the header keeps from its construction: select options and hints of text
    /// boxes. The texts drawn at each frame follow the language by themselves, and the editor window is told by
    /// [`Self::on_language_changed`].
    fn rebuild_labels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.header.update(cx, |header, cx| header.rebuild_labels(window, cx));
        self.general.update(cx, |page, cx| page.rebuild_labels(window, cx));
        self.personal.update(cx, |page, cx| page.rebuild_labels(window, cx));
        self.performance.update(cx, |page, cx| page.rebuild_labels(window, cx));
        self.wallpaper.update(cx, |page, cx| page.rebuild_labels(window, cx));
        self.system.update(cx, |page, cx| page.rebuild_labels(cx));
        self.other.update(cx, |page, cx| page.rebuild_labels(window, cx));
    }

    /// The stored backdrop; None until the service has reported the settings.
    fn backdrop(&self) -> Backdrop {
        self.settings
            .as_ref()
            .map_or(Backdrop::None, |settings| settings.backdrop)
    }

    /// Tells the window which backdrop to draw. A stored value this OS cannot show is applied as opaque; the setting
    /// itself is never rewritten (D-22).
    ///
    /// The opaque fill that gpui-component's Root paints under the view is cleared while a backdrop shows (G-03-5). The
    /// Root is mounted only after the view's constructor returns, so the Welcome that arrived before the window existed
    /// finds no Root: the fill is then applied once more at the end of the current effect cycle.
    fn apply_backdrop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let appearance = theme::appearance(self.backdrop(), self.window_backdrop);
        // Opaque first when the appearance changes, so the accent policy of an earlier Acrylic is cleared before Mica or
        // Tabbed is applied (WR-14); the target is always the last appearance set.
        let steps = theme::appearance_steps(self.applied_appearance, appearance);
        for step in &steps {
            window.set_background_appearance(*step);
        }
        self.applied_appearance = Some(appearance);
        // Windows 11 draws Mica and Tabbed through the DWM system backdrop type, which GPUI sets without clearing it
        // later (WR-14), so Sucrose sets and resets it itself and logs what the OS answered.
        let dwm_result = self
            .window_backdrop
            .then(|| sucrose_platform::current().set_window_backdrop(&*window, self.backdrop()));
        let dwm_text = dwm_result_text(dwm_result.as_ref());
        if matches!(dwm_result, Some(Err(_))) {
            tracing::warn!(dwm_result = %dwm_text, "the OS refused the window backdrop");
        }
        let root_transparent = theme::backdrop_active(self.backdrop(), self.window_backdrop);
        let mounted = theme::apply_root_fill(root_transparent, window, cx);
        tracing::info!(
            backdrop = ?self.backdrop(),
            supported = self.window_backdrop,
            ?appearance,
            ?steps,
            root_transparent,
            dwm_result = %dwm_text,
            "backdrop applied"
        );
        if !mounted {
            cx.defer_in(window, |this, window, cx| {
                let active = theme::backdrop_active(this.backdrop(), this.window_backdrop);
                if !theme::apply_root_fill(active, window, cx) {
                    tracing::warn!("the window has no base root, the backdrop stays covered");
                }
            });
        }
    }

    /// Gives the background layer the stored image, stretch and opacity.
    fn apply_background(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else { return };
        let (path, stretch, opacity) = (
            settings.background_image.clone(),
            settings.background_stretch,
            settings.background_opacity,
        );
        self.background
            .update(cx, |background, cx| background.set(&path, stretch, opacity, window, cx));
    }

    /// Applies the stored theme mode and tells the header what the window shows now.
    fn apply_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mode = self.theme_mode();
        theme::apply_mode(mode, window, cx);
        let dark = theme::effective_dark(mode, window);
        self.header.update(cx, |header, cx| header.set_dark(dark, cx));
    }

    /// Gives every page the settings and the runtime the service reported: the Welcome (`first`, the library is read) and a
    /// `Settings` event (a restore, a reset or a new installation ID: the library is read again only when its location changed).
    fn load_pages(
        &mut self,
        settings: PortalSettings,
        runtime: RuntimeState,
        first: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let culture = settings.culture.clone();
        self.library.update(cx, |library, cx| {
            if first {
                library.load(&settings, cx);
            } else {
                library.update_settings(&settings, cx);
            }
            library.set_runtime(runtime.clone(), cx);
        });
        self.store.update(cx, |store, cx| store.update_settings(&settings, cx));
        self.personal.update(cx, |page, cx| page.load(&settings, window, cx));
        self.performance.update(cx, |page, cx| page.load(&settings, window, cx));
        // The Performance page lists the adapters of the machine each time it is shown, also when the Portal
        // was opened on it.
        if self.mode == Mode::Settings(SettingsTab::Performance) {
            self.link.send(PortalRequest::GetAdapters);
        }
        self.wallpaper.update(cx, |page, cx| page.load(&settings, window, cx));
        self.general.update(cx, |page, cx| {
            page.load(&settings, window, cx);
            page.set_moving(runtime.library_moving, cx);
        });
        if self.mode == Mode::Settings(SettingsTab::General) {
            self.general.update(cx, |page, cx| page.on_opened(cx));
        }
        self.wallpaper.update(cx, |page, cx| page.set_runtime(&runtime, cx));
        // The Portal was opened on the Wallpaper page: it reads the desktop icons now that it can ask.
        if self.mode == Mode::Settings(SettingsTab::Wallpaper) {
            self.wallpaper.read(cx).on_opened(cx);
        }
        self.display
            .update(cx, |display, cx| display.load(&settings, &runtime, cx));
        let cycling = self.header.read(cx).cycling();
        cycling.update(cx, |cycling, cx| cycling.load(&settings, &runtime, window, cx));
        self.other.update(cx, |page, cx| {
            page.load(&settings, window, cx);
            page.set_runtime(&runtime, window, cx);
        });
        self.system.update(cx, |page, cx| page.load(cx));
        // What the crash dialog will need if the Portal panics now (SVC-05, D-31).
        crate::crash::update_context(&settings);
        update::remember_time(&settings.update_time, cx);
        self.settings = Some(settings);
        self.follow_theme_starts(&runtime, cx);
        self.runtime = Some(runtime);
        // The language that started the Portal came from the same stored value, so this applies only
        // when it changed since or the Welcome came after the window opened.
        self.on_language_changed(culture.as_deref(), window, cx);
    }

    /// Applies the theme mode, the backdrop and the background of the stored settings and asks the data question when the service
    /// has no answer (D-42). The window needs the Root, which a Welcome applied inside the constructor does not have yet, so the
    /// question is deferred.
    fn apply_look_and_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_theme(window, cx);
        self.apply_backdrop(window, cx);
        self.apply_background(window, cx);
        cx.defer_in(window, |this, window, cx| this.ask_for_consent(window, cx));
    }

    /// Applies one event of the link to the app.
    pub fn on_link_event(&mut self, event: LinkEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.state = next_state(self.state, &event);
        let connected = self.state == ConnectionState::Connected;
        // An open Edit Theme dialog needs the service to save, and a save in flight ends with the link.
        edit::set_connected(connected, cx);
        // The dialogs that wait for answers of the service read this before they send (and open) anything.
        crate::dialogs::set_link_up(connected, cx);
        self.library
            .update(cx, |library, cx| library.set_connected(connected, cx));
        self.header
            .update(cx, |header, cx| header.set_connected(connected, window, cx));
        self.store.update(cx, |store, cx| store.set_connected(connected, cx));
        self.personal.update(cx, |page, cx| page.set_connected(connected, cx));
        self.general
            .update(cx, |page, cx| page.set_connected(connected, window, cx));
        self.performance
            .update(cx, |page, cx| page.set_connected(connected, cx));
        self.wallpaper.update(cx, |page, cx| page.set_connected(connected, cx));
        self.system.update(cx, |page, cx| page.set_connected(connected, cx));
        self.other.update(cx, |page, cx| page.set_connected(connected, cx));
        if !connected {
            // An import that waits for the service stops waiting: no answer comes any more.
            import::on_disconnected(window, cx);
            // An install that waits for a report of the service ends as a failure: no report comes any more.
            install::on_disconnected(window, cx);
        }
        // An open Create Theme dialog follows the link: down it stops waiting and refuses to send, up it can create again.
        create::set_connected(connected, cx);
        // The Display Preferences dialog drops a mode change whose answer is lost and holds its radios and buttons.
        self.display
            .update(cx, |display, cx| display.set_connected(connected, cx));
        // An open report dialog stops waiting for a check or an upload whose answer is lost with the link.
        report::set_connected(connected, cx);
        if !connected {
            // The memory text shows "—" until the service reports again.
            self.status_bar.update(cx, |bar, cx| bar.set_memory(None, cx));
        }
        if let LinkEvent::Event(event) = event {
            match event {
                PortalEvent::Welcome { settings, runtime } => {
                    // The follow-up after this Welcome brings the current update state; one of an earlier connection is not it.
                    update::forget_state(cx);
                    // Nor is a permission the service of an earlier connection told: this one tells after its Welcome.
                    self.show_permissions(None, cx);
                    self.load_pages(settings, runtime, true, window, cx);
                    // What the lock screen is (DESK-10): a read, so the card menu knows whether to offer Lock Screen and which card is
                    // the current medium. Nothing is changed by it.
                    self.link.send(PortalRequest::GetLockScreen);
                    // The measurement-only switch: the editor opens once, after the first Welcome, without focus when
                    // this window has none.
                    if let Some(folder) = self.measure_editor.take() {
                        tracing::info!("editor opened (measurement switch)");
                        cx.defer_in(window, move |this, window, cx| {
                            this.open_editor(&folder, false, window, cx)
                        });
                    }
                    self.apply_look_and_ask(window, cx);
                }
                PortalEvent::Changed(change) => {
                    // The service stored the answer: a window that is still open has nothing left to ask.
                    if matches!(change, SettingChange::DataConsent { .. }) {
                        consent::close(window, cx);
                    }
                    self.display.update(cx, |display, cx| display.on_setting(&change, cx));
                    // A method that brings the keyboard in has macOS's answer about it read again (06-69). The service
                    // tells the permissions where the OS asks a person for one; nothing polls (D-008).
                    if let SettingChange::InputType(after) = change
                        && self.permissions.is_some()
                        && has_keyboard(after)
                        && !self
                            .settings
                            .as_ref()
                            .is_some_and(|settings| has_keyboard(settings.input_type))
                    {
                        self.link.send(PortalRequest::ReadPermissions);
                    }
                    let cycling = self.header.read(cx).cycling();
                    if let Some(settings) = &mut self.settings {
                        settings.apply(&change);
                        cycling.update(cx, |cycling, cx| cycling.on_setting(settings, &change, window, cx));
                        crate::crash::update_context(settings);
                        self.library
                            .update(cx, |library, cx| library.update_settings(settings, cx));
                        self.store.update(cx, |store, cx| store.update_settings(settings, cx));
                        self.personal
                            .update(cx, |page, cx| page.on_setting(settings, &change, window, cx));
                        self.general
                            .update(cx, |page, cx| page.on_setting(settings, &change, window, cx));
                        self.performance
                            .update(cx, |page, cx| page.on_setting(settings, &change, window, cx));
                        self.wallpaper
                            .update(cx, |page, cx| page.on_setting(settings, &change, window, cx));
                        self.other
                            .update(cx, |page, cx| page.on_setting(settings, &change, window, cx));
                    }
                    if let SettingChange::Culture(culture) = &change
                        && !self.on_language_changed(culture.as_deref(), window, cx)
                    {
                        // The language is saved but this Portal has no texts for it: it stays on the one it had.
                        toast::show_error(tr("Portal.Setting.SaveFailed"), window, cx);
                    }
                    // The switches are not part of the settings view: the editor takes the stored list.
                    if let Some((engine, list)) = saved_list(&change) {
                        self.wallpaper
                            .update(cx, |page, cx| page.on_arguments_saved(engine, list, window, cx));
                    }
                    if matches!(change, SettingChange::ThemeMode(_)) {
                        self.apply_theme(window, cx);
                    }
                    if matches!(change, SettingChange::Backdrop(_)) {
                        self.apply_backdrop(window, cx);
                    }
                    if self.closing_after_hint && matches!(change, SettingChange::HintTrayIcon(_)) {
                        close_portal(window, cx);
                    }
                    // Stretch and opacity apply live to the image that is shown; a new path decodes again.
                    match change {
                        SettingChange::BackgroundImage(_) => self.apply_background(window, cx),
                        SettingChange::BackgroundStretch(stretch) => {
                            self.background
                                .update(cx, |background, cx| background.set_stretch(stretch, cx));
                        }
                        SettingChange::BackgroundOpacity(opacity) => {
                            self.background
                                .update(cx, |background, cx| background.set_opacity(opacity, cx));
                        }
                        _ => {}
                    }
                }
                PortalEvent::Runtime(runtime) => {
                    self.library
                        .update(cx, |library, cx| library.set_runtime(runtime.clone(), cx));
                    self.general
                        .update(cx, |page, cx| page.set_moving(runtime.library_moving, cx));
                    self.wallpaper.update(cx, |page, cx| page.set_runtime(&runtime, cx));
                    self.other.update(cx, |page, cx| page.set_runtime(&runtime, window, cx));
                    self.display
                        .update(cx, |display, cx| display.set_runtime(runtime.clone(), cx));
                    let cycling = self.header.read(cx).cycling();
                    cycling.update(cx, |cycling, cx| cycling.set_runtime(runtime.clone(), cx));
                    self.follow_theme_starts(&runtime, cx);
                    self.runtime = Some(runtime);
                }
                PortalEvent::Startup(info) => {
                    self.general.update(cx, |page, cx| page.on_startup(&info, window, cx));
                }
                PortalEvent::MoveResult(outcome) => {
                    let applied = self
                        .general
                        .update(cx, |page, cx| page.on_move_result(&outcome, window, cx));
                    // The library loads again from the new folder: a changed location makes it scan.
                    if let (Some(location), Some(settings)) = (applied, &mut self.settings) {
                        settings.library_location = location;
                        self.library
                            .update(cx, |library, cx| library.update_settings(settings, cx));
                    }
                }
                PortalEvent::LibraryMaintained(report) => {
                    self.library
                        .update(cx, |library, cx| library.on_maintained(&report, cx));
                    // The user hears about themes that left the library, and where they can get them back.
                    if report.corrupt_moved > 0 {
                        toast::show_info(
                            tr_count_with(
                                "Portal.LibraryPage.CorruptMoved",
                                report.corrupt_moved as usize,
                                &[("bin", &bin_name())],
                            ),
                            window,
                            cx,
                        );
                    }
                }
                PortalEvent::Memory(report) => {
                    self.status_bar.update(cx, |bar, cx| bar.set_memory(Some(report), cx));
                }
                PortalEvent::UseResult { folder, outcome } => {
                    self.library
                        .update(cx, |library, cx| library.on_use_result(&folder, &outcome, cx));
                    // Whatever kept the wallpaper from changing, the user hears it; the old selection stays.
                    if !matches!(outcome, UseOutcome::Applied) {
                        toast::show_error(tr("Portal.LibraryCard.UseFailed"), window, cx);
                    }
                }
                PortalEvent::DesktopIcons { visible, failed } => {
                    // The Hide desktop icons checkbox shows the state the service read; a change that did not happen is
                    // also told to the user.
                    let tell = self
                        .wallpaper
                        .update(cx, |page, cx| page.on_desktop_icons(visible, failed, cx));
                    if tell {
                        toast::show_error(tr("Portal.Setting.SaveFailed"), window, cx);
                    }
                }
                PortalEvent::BackgroundImageFailed => {
                    // The service turned Background Image off (its Changed came first, so the switch already shows off) and
                    // the user hears why.
                    let why = self.wallpaper.read(cx).os_text(
                        "Portal.WallpaperSettingPage.BackgroundImage.Failed",
                        "Portal.WallpaperSettingPage.BackgroundImage.Failed.Os",
                    );
                    toast::show_error(why, window, cx);
                }
                PortalEvent::BackgroundImagePreviousUnknown => {
                    // The setting went off and the picture from before is not known or gone: ours stays, and the user hears
                    // where to choose their own (D-25, macOS).
                    toast::show_info(
                        tr("Portal.WallpaperSettingPage.BackgroundImage.PreviousUnknown"),
                        window,
                        cx,
                    );
                }
                PortalEvent::Rejected { reason, change } => {
                    tracing::warn!(%reason, "the service did not apply a setting");
                    // A refused placement change is the Display Preferences dialog's: its radios show the broadcast mode again.
                    let placement = self.display.update(cx, |display, cx| display.on_rejected(&change, cx));
                    self.wallpaper.update(cx, |page, cx| page.on_rejected(&change, cx));
                    // The control that sent it shows the broadcast value again.
                    let cycling = self.header.read(cx).cycling();
                    if let Some(settings) = &self.settings {
                        cycling.update(cx, |cycling, cx| cycling.on_setting(settings, &change, window, cx));
                        self.personal
                            .update(cx, |page, cx| page.on_setting(settings, &change, window, cx));
                        self.general
                            .update(cx, |page, cx| page.on_setting(settings, &change, window, cx));
                        self.performance
                            .update(cx, |page, cx| page.on_setting(settings, &change, window, cx));
                        self.wallpaper
                            .update(cx, |page, cx| page.on_setting(settings, &change, window, cx));
                        self.other
                            .update(cx, |page, cx| page.on_setting(settings, &change, window, cx));
                    }
                    if self.closing_after_hint {
                        // The hint stays on and shows again next time; the user asked to close.
                        close_portal(window, cx);
                    }
                    let text = if placement {
                        tr("Portal.DisplayPreferences.PlacementFailed")
                    } else {
                        tr("Portal.Setting.SaveFailed")
                    };
                    toast::show_error(text, window, cx);
                }
                PortalEvent::InstallProgress(stage) => install::on_progress(stage, window, cx),
                PortalEvent::RestartFailed { reason } => {
                    // The saved change stays and applies at the next start of a wallpaper.
                    tracing::warn!(%reason, "the service could not restart the wallpapers");
                    toast::show_error(tr("Portal.RestartPrompt.Failed"), window, cx);
                }
                PortalEvent::DevToolsResult { opened } => {
                    // Open DevTools was the user's click; a failure is the only thing they need to hear (D-13).
                    if !opened {
                        toast::show_error(tr("Portal.OtherSettingPage.Developer.OpenDevTools.Failed"), window, cx);
                    }
                }
                PortalEvent::Arguments {
                    engine,
                    user,
                    sucrose,
                    defaults,
                } => {
                    self.wallpaper.update(cx, |page, cx| {
                        page.on_arguments(engine, [user, sucrose, defaults], window, cx)
                    });
                }
                // The answer to the editor's open request goes to the editor window.
                event @ (PortalEvent::Properties(_)
                | PortalEvent::PropertiesBlob { .. }
                | PortalEvent::PropertiesFailed { .. }
                | PortalEvent::PropertyFileResult { .. }) => editor::forward(&event, cx),
                PortalEvent::AlreadyOpen { existing_pid } => {
                    tracing::info!(existing_pid, "already open");
                    cx.quit();
                }
                PortalEvent::Refused { reason } => tracing::warn!(%reason, "the service refused this Portal"),
                PortalEvent::Focus { page } => {
                    if page == Some(sucrose_ipc::portal::PortalPage::Update) {
                        // The service sends the state of a check it started (the tray's Check for Updates, an automatic check that
                        // shows the window) right before this Focus, so the dialog shows that check and asks for nothing. A launcher's
                        // Focus with no running check known (an `UpdateWindow` started while this Portal is open) asks, as About's
                        // Check for Updates does: one action, one request (261216-mot).
                        if !update::service_check_runs(cx) {
                            self.link.send(PortalRequest::CheckForUpdates);
                        }
                        update::open_modal(self.link.clone(), window, cx);
                    } else if let Some(page) = page {
                        self.set_mode(Mode::from_page(page), window, cx);
                    }
                    // macOS orders a window of an application that is not the active one only among its own windows, so
                    // the Portal is activated too. Not for the Update window, which also comes up by itself after an
                    // automatic check.
                    if cfg!(target_os = "macos") && page != Some(sucrose_ipc::portal::PortalPage::Update) {
                        cx.activate(true);
                    }
                    if self.hidden {
                        self.show_main_window("focus", window, cx);
                    } else {
                        // Windows restores a minimized window as part of activating it.
                        window.activate_window();
                    }
                    if page.is_some() {
                        drawing::watch(window, cx);
                    }
                }
                PortalEvent::OpenEditor { monitor_id } => {
                    // Customize Wallpaper of the tray. The service sends it right after the Welcome of a Portal it started
                    // for the click, so it can be among the events applied inside the constructor, where the window has no
                    // Root yet (the toast needs one, docs/GPUI.md "Root surface"): nothing of it runs before the current
                    // effect cycle ends.
                    self.editor_requested = true;
                    cx.defer_in(window, move |this, window, cx| {
                        this.on_tray_customize(&monitor_id, window, cx)
                    });
                }
                PortalEvent::Close => {
                    tracing::info!("the service is stopping, closing the Portal");
                    cx.quit();
                }
                PortalEvent::Adapters {
                    graphics,
                    network,
                    graphic_selected,
                    network_selected,
                } => {
                    tracing::debug!(
                        graphics = graphics.len(),
                        network = network.len(),
                        "the service sent the adapter lists"
                    );
                    self.adapters = AdapterLists {
                        graphics,
                        network,
                        graphic_selected,
                        network_selected,
                    };
                    let adapters = self.adapters.clone();
                    self.performance
                        .update(cx, |page, cx| page.set_adapters(&adapters, window, cx));
                }
                // The answers name the cache files the store page reads (STOR-02); the page decides what they mean.
                PortalEvent::StoreIndex(view) => {
                    // An open Theme Sharing dialog that asked for the index reads its categories from it; the store page, which was
                    // not asked, takes the answer only when it is on screen.
                    let for_share = self
                        .library
                        .update(cx, |library, cx| library.on_store_index(&view, window, cx));
                    if !for_share || self.store.read(cx).shown() {
                        self.store.update(cx, |store, cx| store.on_index(&view, cx));
                    }
                }
                PortalEvent::StoreCard { card, ready } => {
                    self.store.update(cx, |store, cx| store.on_card(&card, ready, cx));
                }
                PortalEvent::StorePreview { card, ready } => {
                    self.store.update(cx, |store, cx| store.on_preview(&card, ready, cx));
                }
                PortalEvent::StoreInstall { card, stage } => {
                    let added = self
                        .store
                        .update(cx, |store, cx| store.on_install(&card, &stage, window, cx));
                    // A theme that was added is in the library folder now: the library page scans it again.
                    if added {
                        self.library.update(cx, |library, cx| library.reload(cx));
                    }
                }
                PortalEvent::Report(state) => report::on_state(state, cx),
                PortalEvent::ThemeDeleted { folder, outcome } => {
                    let library = self.library.clone();
                    library.update(cx, |library, cx| library.on_theme_deleted(&folder, outcome, window, cx));
                }
                // The rows and the end of an import go to the Theme Import dialog; a done import with themes shows them as cards.
                PortalEvent::ImportRow {
                    index, file, outcome, ..
                } => import::on_row(index, file, outcome, window, cx),
                PortalEvent::ImportDone { imported, .. } => {
                    if import::on_done(imported, window, cx) {
                        self.library.update(cx, |library, cx| library.reload(cx));
                    }
                }
                // The answer of a save goes to the Edit Theme dialog; a saved theme shows its new texts after the scan.
                PortalEvent::ThemeSaved { folder, outcome } => {
                    if edit::on_saved(&folder, outcome, window, cx) {
                        self.library.update(cx, |library, cx| library.reload(cx));
                    }
                }
                // The answer of an export goes to the library: the toast, and the Theme Sharing dialog is free again.
                PortalEvent::ExportResult { folder, outcome } => {
                    let library = self.library.clone();
                    library.update(cx, |library, cx| library.on_export_result(&folder, outcome, window, cx));
                }
                // The service changed settings on its own (a new installation ID, D-43): the view it shows is replaced. The pages
                // that show the new fields (Round D, 05-56) read it from here.
                PortalEvent::Settings(settings) => {
                    // Every page shows the new view at once, as after a Welcome; the data question is asked again when the
                    // new view has no answer (a reset or a classic restore, D-42) and closed when it has one.
                    if let Some(runtime) = self.runtime.clone() {
                        self.load_pages(settings, runtime, false, window, cx);
                        if self.settings.as_ref().is_some_and(|settings| settings.consent_answered) {
                            consent::close(window, cx);
                        }
                        self.apply_look_and_ask(window, cx);
                    } else {
                        self.other
                            .update(cx, |page, cx| page.replace_settings(&settings, window, cx));
                        update::remember_time(&settings.update_time, cx);
                        self.settings = Some(settings);
                    }
                }
                // How a System job ended: the System page ends its Working state and says so in a toast (SVC-07, SVC-08).
                PortalEvent::System(result) => {
                    tracing::debug!(action = ?result.action, outcome = ?result.outcome, "the service sent a system result");
                    self.system.update(cx, |page, cx| page.on_result(&result, window, cx));
                }
                // The folder sizes of the System page (SVC-08): its hints and its clears follow them.
                PortalEvent::SystemSizes(sizes) => {
                    tracing::trace!(?sizes, "the service sent the system sizes");
                    self.system.update(cx, |page, cx| page.on_sizes(sizes, cx));
                }
                // Where an update check is (SVC-03): the Update window draws it and keeps the latest one for a window opened later.
                PortalEvent::UpdateState(view) => {
                    tracing::debug!(stage = ?view.stage, failure = ?view.failure, "the service sent an update state");
                    update::on_state(view, window, cx);
                }
                // The lock screen's state and Apply (DESK-10): the library keeps the state for the card menu and hands all three to an
                // open Lock Screen dialog.
                PortalEvent::LockScreen(view) => {
                    tracing::debug!(enabled = view.enabled, live = ?view.live, applying = view.applying, "the service sent the lock screen state");
                    self.library
                        .update(cx, |library, cx| library.set_lock_screen(view, window, cx));
                }
                PortalEvent::LockScreenProgress(progress) => {
                    tracing::debug!(?progress, "the service sent a lock screen progress");
                    self.library
                        .update(cx, |library, cx| library.on_lock_progress(progress, window, cx));
                }
                PortalEvent::LockScreenApplied(outcome) => {
                    tracing::debug!(?outcome, "the service sent a lock screen outcome");
                    self.library
                        .update(cx, |library, cx| library.on_lock_applied(outcome, window, cx));
                }
                // The notices the service keeps (SVC-05, D-31): the banners under the connection banner follow them.
                PortalEvent::Notices(notices) => {
                    tracing::debug!(
                        service = notices.service.is_some(),
                        monitors = notices.monitors.len(),
                        "the service sent the notices"
                    );
                    self.notices = notices;
                    self.follow_audio_banner(cx);
                    cx.notify();
                }
                // What the OS has not allowed (06-61): the permission banner and the notes of three pages follow it.
                PortalEvent::Permissions(view) => {
                    tracing::debug!(
                        causes = view.causes.len(),
                        "the service sent what the OS has not allowed"
                    );
                    self.show_permissions(Some(view), cx);
                    cx.notify();
                }
                // macOS keeps the wallpaper from a device of the home network (06-71, D-18): one warning with the way
                // to the switch. Sucrose asked macOS nothing; the question came with the wallpaper itself.
                PortalEvent::LocalNetworkBlocked => {
                    let app = cx.weak_entity();
                    let open = toast::ToastAction::new(tr("Portal.Permission.OpenSettings"), move |_, cx| {
                        let _ = app.update(cx, |app, cx| {
                            app.general
                                .update(cx, |page, cx| page.open_settings_pane(SettingsPane::LocalNetwork, cx));
                        });
                    });
                    // A Portal that connects later is told with its Welcome, so this can be among the events applied
                    // inside the constructor, where the window has no Root for the toast yet.
                    cx.defer_in(window, move |_, window, cx| {
                        let text = tr("Portal.Permission.LocalNetwork.Denied");
                        toast::show_warning("", text, vec![open], window, cx);
                    });
                }
                // Where cycling is (SVC-01, D-21): the Wallpaper Cycling dialog counts down from it.
                PortalEvent::Cycling(view) => {
                    tracing::debug!(
                        next_in_ms = ?view.next_in_ms,
                        paused = view.paused_by.is_some(),
                        too_few = view.too_few,
                        "the service sent the cycling view"
                    );
                    let cycling = self.header.read(cx).cycling();
                    cycling.update(cx, |cycling, cx| cycling.set_view(view, cx));
                }
                // The stages of a publish go to the open Theme Sharing dialog (THEM-05).
                PortalEvent::Publish(stage) => {
                    tracing::debug!(?stage, "the service sent a publish stage");
                    self.library
                        .update(cx, |library, cx| library.on_publish(stage, window, cx));
                }
                // The stages of a create go to the Create Theme dialog; a theme that is in the library shows as a card.
                PortalEvent::CreateProgress(stage) => {
                    if create::on_stage(stage, window, cx) {
                        self.library.update(cx, |library, cx| library.reload(cx));
                    }
                }
                PortalEvent::Engines(report) => {
                    tracing::debug!(
                        engines = report.engines.len(),
                        fallbacks = report.fallbacks.len(),
                        "the service sent the engine report"
                    );
                    self.library
                        .update(cx, |library, cx| library.set_engines(report.clone(), cx));
                    self.display
                        .update(cx, |display, cx| display.set_engines(report.clone(), cx));
                    self.wallpaper
                        .update(cx, |page, cx| page.set_engines(&report, window, cx));
                    // A fallback the user was not told about yet and did not snooze raises one warning toast (D-16).
                    for fallback in toast::fresh_fallbacks(&report.fallbacks, &mut self.announced_fallbacks) {
                        let engine = fallback.configured;
                        let link = self.link.clone();
                        let engine_name = tr(engine_label_key(engine, std::env::consts::OS));
                        let playing_name = tr(engine_label_key(fallback.playing, std::env::consts::OS));
                        // A file the engine cannot decode is told apart from an engine that is not there (06-CONTEXT D-57).
                        let codec = fallback.cause == FallbackCauseView::Codec;
                        let mut actions = Vec::new();
                        if toast::offers_mpv(&fallback) {
                            let link = link.clone();
                            let use_mpv =
                                toast::ToastAction::new(tr("Portal.FallbackToast.Codec.UseMpv"), move |_, _| {
                                    link.send(PortalRequest::Change(SettingChange::VideoEngine(
                                        EngineType::MpvPlayerLive,
                                    )));
                                });
                            actions.push(use_mpv.primary());
                        }
                        // Install or Repair only when the service can install the missing part itself (UI-SPEC E3).
                        if !codec && let Some(action) = engine_install_action(Some(&report), engine) {
                            let link = link.clone();
                            let key = if action.repair {
                                "Portal.FallbackToast.Repair"
                            } else {
                                "Portal.FallbackToast.Install"
                            };
                            actions.push(toast::ToastAction::new(
                                tr_with(key, &[("engine", &engine_name)]),
                                move |window, cx| open_install_dialog(action.prerequisite, link.clone(), window, cx),
                            ));
                        }
                        actions.push(toast::ToastAction::new(
                            tr("Portal.FallbackToast.Snooze"),
                            move |_, _| {
                                link.send(PortalRequest::SnoozeFallback { engine });
                            },
                        ));
                        let (title, body) = if codec {
                            (
                                tr("Portal.FallbackToast.Codec.Title"),
                                tr_with("Portal.FallbackToast.Codec.Body", &[("fallback", &playing_name)]),
                            )
                        } else {
                            (
                                tr_with("Portal.FallbackToast.Title", &[("engine", &engine_name)]),
                                tr_with("Portal.FallbackToast.Body", &[("fallback", &playing_name)]),
                            )
                        };
                        // The report follows the Welcome in the same pass of the service, so it can be among the events
                        // applied inside the constructor, where the window has no Root for the toast yet: it is raised
                        // when the current effect cycle ends.
                        cx.defer_in(window, move |_, window, cx| {
                            toast::show_warning(title, body, actions, window, cx);
                        });
                    }
                    self.engines = Some(report);
                }
            }
        }
        cx.notify();
    }
}

/// What the DWM call answered, for the log: "skipped" when it was not made, the HRESULT bits in hex, or the error text.
fn dwm_result_text(result: Option<&Result<(), sucrose_platform::PlatformError>>) -> String {
    match result {
        None => "skipped".to_owned(),
        Some(Ok(())) => "0x00000000".to_owned(),
        #[allow(clippy::cast_sign_loss, reason = "the HRESULT is shown as its bit pattern")]
        Some(Err(sucrose_platform::PlatformError::Os { code, .. })) => format!("{:#010x}", *code as u32),
        Some(Err(error)) => error.to_string(),
    }
}

impl PortalApp {
    /// Keeps what the service told about the permissions, `None` before it told, and hands it to the pages whose notes
    /// follow it.
    fn show_permissions(&mut self, told: Option<PermissionsView>, cx: &mut Context<Self>) {
        self.permissions = told;
        let view = self.permissions.clone().unwrap_or_default();
        self.general.update(cx, |page, cx| page.set_permissions(&view, cx));
        self.wallpaper.update(cx, |page, cx| page.set_permissions(&view, cx));
        self.performance.update(cx, |page, cx| page.set_permissions(&view, cx));
        self.follow_audio_banner(cx);
    }

    /// Tells the General page whether the permission banner says the sentence of its Sound group now. To be called after
    /// every change of what [`PortalApp::banner_cause`] reads.
    fn follow_audio_banner(&mut self, cx: &mut Context<Self>) {
        let shown = self.banner_cause() == Some(PermissionCause::SystemAudioDenied);
        self.general.update(cx, |page, cx| page.set_audio_banner(shown, cx));
    }

    /// A button of a permission note on one of those pages. The button of the offer about Accessibility raises macOS's
    /// own question at its first press ([`AccessibilityPress`]); every other press opens the pane of the button, which
    /// needs no service.
    fn on_note_button(&mut self, button: NoteButton, cx: &mut Context<Self>) {
        let connected = self.state == ConnectionState::Connected;
        if button.0 == SettingsPane::Accessibility && self.accessibility.asks(connected) {
            self.link.send(PortalRequest::AskAccessibility);
        } else {
            self.general
                .update(cx, |page, cx| page.open_settings_pane(button.0, cx));
        }
    }

    /// Where `now` runs a theme that the state before did not run, a dismissed permission banner may show again.
    fn follow_theme_starts(&mut self, now: &RuntimeState, cx: &mut Context<Self>) {
        if theme_started(self.runtime.as_ref(), now) {
            self.audio_banner_dismissed = false;
            self.follow_audio_banner(cx);
        }
    }

    /// The cause the permission banner names, while one holds and there is room for it (06-UI-SPEC "Permission note").
    fn banner_cause(&self) -> Option<PermissionCause> {
        banner::permission_banner(
            &self.permissions.as_ref()?.causes,
            self.audio_banner_dismissed,
            banner::notice_banners(&self.notices).len(),
        )
    }

    /// The permission banner of [`PortalApp::banner_cause`].
    fn permission_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let cause = self.banner_cause()?;
        let dismiss = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.audio_banner_dismissed = true;
            this.follow_audio_banner(cx);
            cx.notify();
        });
        let open = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.general.update(cx, |page, cx| page.open_audio_pane(cx));
        });
        Some(banner::permission_notice(cause, Box::new(dismiss), Box::new(open), cx))
    }

    /// The notice banners of the notices the service keeps, each pressing a button into [`PortalApp::on_notice_button`].
    fn notice_banners(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        banner::notice_banners(&self.notices)
            .iter()
            .enumerate()
            .map(|(index, notice)| {
                let this = cx.weak_entity();
                banner::notice_banner(notice, index, move |button, window, cx| {
                    this.update(cx, |app, cx| app.on_notice_button(button, window, cx)).ok();
                })
            })
            .collect()
    }

    /// A button of a notice banner was pressed: Dismiss Notice and Start Wallpaper Again send their request at once; Create Log
    /// Bundle asks the OS where to save the zip (off the UI thread, one dialog at a time) and sends the path it gets.
    fn on_notice_button(&mut self, button: banner::NoticeButton, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(request) = button.request() {
            self.link.send(request);
            return;
        }
        if self.bundle_dialog_open {
            return;
        }
        self.bundle_dialog_open = true;
        let name = sucrose_platform::local_stamp(std::time::SystemTime::now())
            .map_or_else(|| "sucrose_log.zip".to_owned(), banner::bundle_file_name);
        let link = self.link.clone();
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
                cx.update(|_, cx| {
                    this.update(cx, |app, _| app.bundle_dialog_open = false).ok();
                })
                .ok();
                // The path is the person's own choice and is never logged.
                match chosen.map(|path| path.into_os_string().into_string()) {
                    Some(Ok(text)) => link.send(banner::bundle_request(text)),
                    Some(Err(_)) => tracing::info!("the chosen log bundle path is not text, nothing was saved"),
                    None => {}
                }
            })
            .detach();
    }
}

impl Render for PortalApp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The page tint is translucent while a backdrop shows through it (UI-SPEC Color).
        let image_active = self.background.read(cx).is_active();
        let alpha = theme::page_alpha(
            theme::backdrop_active(self.backdrop(), self.window_backdrop),
            image_active,
        );
        // From the bottom: the window backdrop, the background image, the tinted page, the content.
        div().relative().size_full().child(self.background.clone()).child(
            v_flex()
                .size_full()
                .bg(cx.theme().background.opacity(alpha))
                .text_color(cx.theme().foreground)
                .child(theme::title_bar().child(theme::title_text(crate::window_title())))
                .child(self.header.clone())
                .when_some(
                    banner::connection_banner(self.state, cx.listener(|this, _: &ClickEvent, _, _| this.link.retry())),
                    |column, banner| column.child(banner),
                )
                // The notice banners stack under the connection banner, two at most (SVC-05, D-31).
                .children(self.notice_banners(cx))
                // The permission banner is the last of them, and only where fewer than two notices stand (06-62).
                .when_some(self.permission_banner(cx), |column, banner| column.child(banner))
                // The rule banner belongs to the Performance tab only (D-27).
                .when_some(
                    matches!(self.mode, Mode::Settings(SettingsTab::Performance))
                        .then(|| banner::rule_banner(self.runtime.as_ref()))
                        .flatten(),
                    |column, banner| column.child(banner),
                )
                .child(v_flex().flex_1().min_h_0().child(match self.mode {
                    Mode::Library => match self.page {
                        TopPage::Library => self.library.clone().into_any_element(),
                        TopPage::Store => self.store.clone().into_any_element(),
                    },
                    Mode::Settings(SettingsTab::Personal) => self.personal.clone().into_any_element(),
                    Mode::Settings(SettingsTab::General) => self.general.clone().into_any_element(),
                    Mode::Settings(SettingsTab::Performance) => self.performance.clone().into_any_element(),
                    Mode::Settings(SettingsTab::Wallpaper) => self.wallpaper.clone().into_any_element(),
                    Mode::Settings(SettingsTab::System) => self.system.clone().into_any_element(),
                    Mode::Settings(SettingsTab::Other) => self.other.clone().into_any_element(),
                }))
                .child(self.status_bar.clone()),
        )
    }
}

/// Whether a monitor of `now` plays a theme that no monitor of `before` played: the start of a theme, as the Portal
/// sees it.
fn theme_started(before: Option<&RuntimeState>, now: &RuntimeState) -> bool {
    fn playing(state: &RuntimeState) -> impl Iterator<Item = &str> {
        state
            .displays
            .iter()
            .filter(|display| display.running)
            .filter_map(|display| display.theme.as_deref())
    }
    playing(now).any(|theme| !before.is_some_and(|before| playing(before).any(|ran| ran == theme)))
}

/// The folder of the theme the monitor `monitor` shows, read from the service's last runtime state: `monitor` is the
/// monitor's device name or its stable id. `None` when the state is not known yet, the monitor is not one of its displays,
/// or no theme is assigned to it.
fn theme_on(runtime: Option<&RuntimeState>, monitor: &str) -> Option<String> {
    runtime?
        .displays
        .iter()
        .find(|display| display.device_name == monitor || display.monitor_id == monitor)?
        .theme
        .clone()
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, path::PathBuf, rc::Rc};

    use gpui_kit::component::WindowExt as _;
    use gpui_kit::{AppContext as _, Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, px, size};
    use sucrose_core::{
        language::{Language, Source},
        settings::{EngineType, InputType},
        theme::WallpaperType,
    };
    use sucrose_ipc::portal::{
        DisplayView, EngineReportView, FallbackCauseView, FallbackView, MaintainReport, NoticesView, PermissionCause,
        PermissionsView, PortalEvent, PortalPage, PortalRequest, PortalSettings, RuleState, RuntimeState,
        ServiceNoticeView, SettingChange, StartupInfo, StartupMode, UpdateStage, UpdateView,
    };
    use sucrose_platform::{PlatformError, SettingsPane};

    use std::time::Duration;

    use super::{
        EDITOR_REQUEST_WAIT, Mode, PortalApp, SettingsTab, TopPage, UnseenWindow, dwm_result_text, editor, should_quit,
        theme_on,
    };
    use crate::{
        close::HIDDEN_BEFORE_CLOSE,
        dialogs::consent,
        i18n,
        ipc::{LinkEvent, ServiceLink},
        library::Customize,
        theme,
    };

    /// The width of the windows the layout tests open, in logical pixels.
    const WIDTH: f32 = 1000.0;
    /// How far inside its edge of the window the title may sit: the padding of the title bar, which is 12 px, or the 80 px
    /// macOS keeps free at the left for its own window buttons.
    const TITLE_EDGE: f32 = 100.0;
    /// How far inside the right edge the title ends at least in a right-to-left language: the 12 px of the title bar at
    /// its start edge. On Windows and Linux the component pads that edge; on macOS it pads only the left, and
    /// `theme::title_bar` adds the room.
    const TITLE_INSET: f32 = 12.0;

    /// The Portal window as it opens before the service has answered (no Welcome among the early events), in the language
    /// of `code`. The sender keeps the channel of the link's events open, as a connecting Portal has it.
    fn portal_before_the_welcome<'a>(
        code: &str,
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<PortalApp>,
        &'a mut VisualTestContext,
        async_channel::Sender<LinkEvent>,
    ) {
        cx.update(gpui_kit::init);
        cx.update(theme::install);
        cx.update(|cx| {
            let language = Language::from_code(code).expect("one of the 25 languages");
            i18n::apply_language(language, Source::Os, cx);
        });
        let (link, _queue) = ServiceLink::recording();
        let (sender, events) = async_channel::bounded(1);
        let slot: Rc<RefCell<Option<Entity<PortalApp>>>> = Rc::default();
        let handed = slot.clone();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let app =
                cx.new(|cx| PortalApp::new(PortalPage::Library, link, false, false, Vec::new(), events, window, cx));
            *handed.borrow_mut() = Some(app.clone());
            gpui_kit::base::Root::new(app, window, cx)
        });
        let app = slot.borrow().clone().expect("the app was built with the window");
        window.simulate_resize(size(px(WIDTH), px(600.)));
        draw(window);
        (app, window, sender)
    }

    /// Lets the pending work run and draws one frame of the window.
    fn draw(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
    }

    /// The bounds of the element a view marked with `debug_selector` as `name`, in the frame drawn last.
    fn bounds_of(name: &'static str, window: &mut VisualTestContext) -> Bounds<Pixels> {
        window
            .debug_bounds(name)
            .unwrap_or_else(|| panic!("the window has {name}"))
    }

    /// The Store tab shows the store page and asks the service for the index once; the search box stays (the store has its own
    /// text) and Display Preferences, which are the library's, are not drawn there. The Library tab brings them back and the
    /// store lets go of its page.
    #[gpui_kit::test]
    fn store_tab_opens_the_store_and_asks_for_the_index(cx: &mut TestAppContext) {
        let (app, window, _events, requests) = portal_started_with(vec![welcome("", Vec::new())], cx);
        draw(window);
        let _ = requests.try_iter().count();
        assert!(
            window.debug_bounds("header-search").is_some()
                && window.debug_bounds("display-preferences-button").is_some()
        );
        assert!(
            window.debug_bounds("header-store-tab").is_some(),
            "the header has the Store tab"
        );
        assert!(
            bounds_of("header-library-tab", window).right() <= bounds_of("header-store-tab", window).left(),
            "the Store tab follows the Library tab"
        );

        let tab = bounds_of("header-store-tab", window);
        window.simulate_click(tab.center(), Modifiers::none());
        draw(window);

        let asked = requests
            .try_iter()
            .filter(|request| matches!(request, PortalRequest::StoreRefresh))
            .count();
        assert_eq!(asked, 1, "choosing the Store tab sends one StoreRefresh");
        assert_eq!(app.read_with(window, |app, _| app.page), TopPage::Store);
        assert!(
            window.debug_bounds("header-search").is_some()
                && window.debug_bounds("display-preferences-button").is_none(),
            "the store page has the search box and no Display Preferences"
        );
        assert!(
            window.debug_bounds("store-loading").is_some(),
            "the first load shows the skeleton"
        );

        let tab = bounds_of("header-library-tab", window);
        window.simulate_click(tab.center(), Modifiers::none());
        draw(window);

        assert_eq!(app.read_with(window, |app, _| app.page), TopPage::Library);
        assert!(
            window.debug_bounds("header-search").is_some()
                && window.debug_bounds("display-preferences-button").is_some()
        );
        assert!(window.debug_bounds("store-loading").is_none());
        assert_eq!(
            requests
                .try_iter()
                .filter(|request| matches!(request, PortalRequest::StoreRefresh))
                .count(),
            0,
            "going back to the library asks for nothing"
        );
    }

    /// The cold start (docs/GPUI.md "Right-to-left (D-23)"): the Portal had to start the service, so its window opened in
    /// the OS language before the stored one was known. The Welcome that arrives afterwards applies the stored language
    /// as a live switch does: the direction turns and the header is mirrored in the next frame.
    #[gpui_kit::test]
    fn a_welcome_after_the_window_opened_mirrors_the_portal(cx: &mut TestAppContext) {
        let (app, window, _events) = portal_before_the_welcome("EN", cx);
        assert!(!theme::direction().is_rtl(), "the window opened left to right");
        let (tab, gear) = (
            bounds_of("header-library-tab", window),
            bounds_of("header-settings-gear", window),
        );
        assert!(
            tab.right() <= gear.left(),
            "before the Welcome the Library tab {tab:?} is left of the gear {gear:?}"
        );

        let settings = PortalSettings {
            culture: Some("AR".to_owned()),
            ..PortalSettings::default()
        };
        let runtime = RuntimeState {
            selected: None,
            running: false,
            rule: RuleState::None,
            rule_condition: None,
            library_moving: false,
            tray_visible: false,
            running_engines: Vec::new(),
            displays: Vec::new(),
        };
        app.update_in(window, |app, window, cx| {
            app.on_link_event(LinkEvent::Event(PortalEvent::Welcome { settings, runtime }), window, cx);
        });
        draw(window);

        assert!(theme::direction().is_rtl(), "the stored language was applied");
        let (tab, gear) = (
            bounds_of("header-library-tab", window),
            bounds_of("header-settings-gear", window),
        );
        assert!(
            gear.right() <= tab.left(),
            "after the Welcome the Library tab {tab:?} is right of the gear {gear:?}"
        );
    }

    fn view(device: &str, theme: Option<&str>) -> sucrose_ipc::portal::DisplayView {
        sucrose_ipc::portal::DisplayView {
            monitor_id: format!("stable-{device}"),
            device_name: device.to_owned(),
            number: 1,
            rect: [0; 4],
            primary: false,
            connected: true,
            theme: theme.map(str::to_owned),
            running: theme.is_some(),
            engine: None,
        }
    }

    #[test]
    fn the_tray_names_a_monitor_and_the_portal_finds_its_theme_from_its_own_view() {
        let runtime = RuntimeState {
            selected: None,
            running: true,
            rule: RuleState::None,
            rule_condition: None,
            library_moving: false,
            tray_visible: true,
            running_engines: Vec::new(),
            displays: vec![view("\\\\.\\DISPLAY1", Some("rain")), view("\\\\.\\DISPLAY9", None)],
        };

        assert_eq!(theme_on(Some(&runtime), "\\\\.\\DISPLAY1").as_deref(), Some("rain"));
        assert_eq!(
            theme_on(Some(&runtime), "stable-\\\\.\\DISPLAY1").as_deref(),
            Some("rain"),
            "the stable id names the monitor too"
        );
        assert_eq!(
            theme_on(Some(&runtime), "\\\\.\\DISPLAY9"),
            None,
            "a monitor without a theme"
        );
        assert_eq!(
            theme_on(Some(&runtime), "\\\\.\\DISPLAY7"),
            None,
            "a monitor the state does not know"
        );
        assert_eq!(theme_on(Some(&runtime), ""), None);
        assert_eq!(theme_on(None, "\\\\.\\DISPLAY1"), None, "no state yet");
    }

    const D1: &str = "\\\\.\\DISPLAY1";

    /// In Span the service tells the Portal that every connected monitor shows the one theme, and its tray names one of
    /// those monitors: the span surface itself ("span:all") is no display of the Portal and has no properties (T-05-14).
    #[test]
    fn a_span_theme_is_found_through_a_connected_monitor_and_not_through_the_span_surface() {
        let LinkEvent::Event(PortalEvent::Welcome { runtime, .. }) =
            welcome("", vec![view(D1, Some("main")), view(D9, Some("main"))])
        else {
            unreachable!("welcome builds a Welcome");
        };

        assert_eq!(theme_on(Some(&runtime), D1).as_deref(), Some("main"));
        assert_eq!(theme_on(Some(&runtime), "span:all"), None);
    }

    /// The Welcome of a service whose library is at `location` and whose monitors show `displays`. The stored language is
    /// English, so the run does not depend on the OS language of the machine.
    fn welcome(location: &str, displays: Vec<DisplayView>) -> LinkEvent {
        let settings = PortalSettings {
            library_location: location.to_owned(),
            culture: Some("EN".to_owned()),
            // The data question has its own tests; a Welcome of the others carries an answer, or its window would cover the page.
            consent_answered: true,
            ..PortalSettings::default()
        };
        let runtime = RuntimeState {
            selected: None,
            running: true,
            rule: RuleState::None,
            rule_condition: None,
            library_moving: false,
            tray_visible: true,
            running_engines: Vec::new(),
            displays,
        };
        LinkEvent::Event(PortalEvent::Welcome { settings, runtime })
    }

    /// Customize Wallpaper of the tray for the monitor `monitor`, as the service sends it.
    fn tray_customize(monitor: &str) -> LinkEvent {
        LinkEvent::Event(PortalEvent::OpenEditor {
            monitor_id: monitor.to_owned(),
        })
    }

    /// The Portal window opened the way `main` opens it: the view is built inside the build closure of the window, where
    /// `early` (the events that were ready before the window existed) is applied, and the Root is put around it only
    /// afterwards. Returns the app, its window, the sender of later link events and the requests the Portal sends.
    fn portal_started_with(
        early: Vec<LinkEvent>,
        cx: &mut TestAppContext,
    ) -> (
        Entity<PortalApp>,
        &mut VisualTestContext,
        async_channel::Sender<LinkEvent>,
        crossbeam_channel::Receiver<PortalRequest>,
    ) {
        portal_started(early, false, cx)
    }

    /// [`portal_started_with`] for a window opened hidden (`hidden`) or shown, as `main` builds it.
    fn portal_started(
        early: Vec<LinkEvent>,
        hidden: bool,
        cx: &mut TestAppContext,
    ) -> (
        Entity<PortalApp>,
        &mut VisualTestContext,
        async_channel::Sender<LinkEvent>,
        crossbeam_channel::Receiver<PortalRequest>,
    ) {
        cx.update(gpui_kit::init);
        cx.update(theme::install);
        let (link, requests) = ServiceLink::recording();
        let (sender, events) = async_channel::unbounded();
        let slot: Rc<RefCell<Option<Entity<PortalApp>>>> = Rc::default();
        let handed = slot.clone();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let app = cx.new(|cx| PortalApp::new(PortalPage::Library, link, false, hidden, early, events, window, cx));
            *handed.borrow_mut() = Some(app.clone());
            gpui_kit::base::Root::new(app, window, cx)
        });
        let app = slot.borrow().clone().expect("the app was built with the window");
        window.run_until_parked();
        (app, window, sender, requests)
    }

    /// The toasts the window shows.
    fn toasts(window: &mut VisualTestContext) -> usize {
        window.update(|window, cx| window.notifications(cx).len())
    }

    /// The notices the service sends draw as banners under the header, two at most, and their buttons send their requests: Dismiss
    /// Notice and Start Wallpaper Again at once, Create Log Bundle only after a save dialog (SVC-05, D-31).
    #[gpui_kit::test]
    fn the_notices_of_the_service_draw_as_banners_and_their_buttons_send_their_requests(cx: &mut TestAppContext) {
        use crate::banner::NoticeButton;
        use sucrose_ipc::portal::{NoticeKindView, NoticesView, ServiceNoticeView};

        let (app, window, events, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        draw(window);
        assert!(window.debug_bounds("notice-banner-0").is_none(), "no notice, no banner");
        let _ = requests.try_iter().count();

        events
            .try_send(LinkEvent::Event(PortalEvent::Notices(NoticesView {
                service: Some(ServiceNoticeView { report_saved: true }),
                monitors: vec!["DISPLAY1".to_owned(), "DISPLAY2".to_owned(), "DISPLAY3".to_owned()],
            })))
            .expect("the app takes the event");
        draw(window);
        let first = bounds_of("notice-banner-0", window);
        let second = bounds_of("notice-banner-1", window);
        assert!(
            first.bottom() <= second.top(),
            "the service notice is above the renderer notice"
        );
        assert!(window.debug_bounds("notice-banner-2").is_none(), "two banners at most");

        let mut calls = Vec::new();
        for button in [
            NoticeButton::Dismiss(NoticeKindView::Service),
            NoticeButton::StartAgain,
            NoticeButton::Dismiss(NoticeKindView::Renderer),
        ] {
            app.update_in(window, |app, window, cx| app.on_notice_button(button, window, cx));
            calls.extend(requests.try_iter());
        }
        assert_eq!(
            calls,
            [
                PortalRequest::DismissNotice(NoticeKindView::Service),
                PortalRequest::StartWallpaperAgain,
                PortalRequest::DismissNotice(NoticeKindView::Renderer),
            ]
        );

        events
            .try_send(LinkEvent::Event(PortalEvent::Notices(NoticesView::default())))
            .expect("the app takes the event");
        draw(window);
        assert!(
            window.debug_bounds("notice-banner-0").is_none(),
            "the service cleared the notices"
        );
    }

    /// The folders the Portal asked the service to open the properties of.
    fn opened(requests: &crossbeam_channel::Receiver<PortalRequest>) -> Vec<String> {
        requests
            .try_iter()
            .filter_map(|request| match request {
                PortalRequest::OpenProperties { folder } => Some(folder),
                _ => None,
            })
            .collect()
    }

    /// The tray started the Portal for Customize: the service sends OpenEditor right after the Welcome, so both are among
    /// the events applied inside the constructor, before the window has its Root. A monitor this Portal knows no theme on
    /// (the id is not one of its displays) gives the "no properties" toast once the Root exists, never a panic.
    #[gpui_kit::test]
    fn a_tray_customize_that_arrives_with_the_welcome_for_an_unknown_monitor_gives_the_toast_and_no_panic(
        cx: &mut TestAppContext,
    ) {
        let early = vec![
            LinkEvent::Connected,
            welcome("", vec![view(D1, Some("rain"))]),
            tray_customize("span:all"),
        ];

        let (_app, window, _events, requests) = portal_started_with(early, cx);

        assert_eq!(toasts(window), 1, "one toast says the monitor has nothing to customize");
        assert!(opened(&requests).is_empty(), "no editor was opened");
        assert_eq!(window.windows().len(), 1, "the Portal window is the only one");
    }

    /// The same start for a monitor that shows a theme: the editor window opens for it.
    #[gpui_kit::test]
    fn a_tray_customize_that_arrives_with_the_welcome_opens_the_editor_for_the_theme_of_the_monitor(
        cx: &mut TestAppContext,
    ) {
        let early = vec![
            LinkEvent::Connected,
            welcome("", vec![view(D1, Some("rain"))]),
            tray_customize(D1),
        ];

        let (_app, window, _events, requests) = portal_started_with(early, cx);

        assert_eq!(
            opened(&requests),
            ["rain"],
            "the editor asks for the document of the theme"
        );
        assert_eq!(window.windows().len(), 2, "the Portal window and the editor window");
        assert_eq!(toasts(window), 0);
    }

    /// The engine report follows the Welcome in the same pass of the service, so it is among the early events too: the
    /// fallback toast it raises waits for the Root as well.
    #[gpui_kit::test]
    fn an_engine_report_that_arrives_with_the_welcome_raises_its_fallback_toast_once_the_root_exists(
        cx: &mut TestAppContext,
    ) {
        let report = EngineReportView {
            engines: Vec::new(),
            supported: Vec::new(),
            playable: Vec::new(),
            offered: Vec::new(),
            fallbacks: vec![FallbackView {
                kind: WallpaperType::Web,
                configured: EngineType::WebViewLive,
                playing: EngineType::CefSharpLive,
                notify: true,
                cause: FallbackCauseView::Unavailable,
            }],
        };
        let early = vec![
            LinkEvent::Connected,
            welcome("", Vec::new()),
            LinkEvent::Event(PortalEvent::Engines(report)),
        ];

        let (_app, window, _events, _requests) = portal_started_with(early, cx);

        assert_eq!(toasts(window), 1, "the fallback is announced once");
    }

    /// The report of a video the built-in player cannot decode, which `playing` plays instead.
    fn codec_report(playing: EngineType) -> EngineReportView {
        EngineReportView {
            engines: Vec::new(),
            supported: Vec::new(),
            playable: Vec::new(),
            offered: Vec::new(),
            fallbacks: vec![FallbackView {
                kind: WallpaperType::Video,
                configured: EngineType::NebulaLive,
                playing,
                notify: true,
                cause: FallbackCauseView::Codec,
            }],
        }
    }

    /// The codec toast says that the file is the reason and offers mpv for videos (06-CONTEXT D-57 (2) and (8)).
    #[gpui_kit::test]
    fn a_codec_fallback_raises_the_codec_toast_with_its_mpv_button(cx: &mut TestAppContext) {
        let early = vec![
            LinkEvent::Connected,
            welcome("", Vec::new()),
            LinkEvent::Event(PortalEvent::Engines(codec_report(EngineType::MpvPlayerLive))),
        ];
        crate::i18n::test_log::start();

        let (_app, window, _events, requests) = portal_started_with(early, cx);

        assert_eq!(toasts(window), 1);
        let drawn: Vec<String> = crate::i18n::test_log::take().into_iter().map(|(key, _)| key).collect();
        let has = |key: &str| drawn.iter().any(|drawn| drawn == key);
        for part in ["Title", "Body", "UseMpv"] {
            assert!(has(&format!("Portal.FallbackToast.Codec.{part}")), "{part}: {drawn:?}");
        }
        assert!(has("Portal.FallbackToast.Snooze"), "{drawn:?}");
        assert!(
            !has("Portal.FallbackToast.Title"),
            "the engine is not called unavailable"
        );
        let _ = requests.try_iter().count();
        // The toast slides in before its button can be pressed.
        window.executor().advance_clock(std::time::Duration::from_secs(1));
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        let button = window.debug_bounds("toast-action-0").expect("the mpv button");
        window.simulate_click(button.center(), gpui_kit::Modifiers::none());
        window.run_until_parked();

        assert_eq!(
            requests.try_iter().collect::<Vec<_>>(),
            [PortalRequest::Change(SettingChange::VideoEngine(
                EngineType::MpvPlayerLive
            ))]
        );
    }

    /// An answer of the service about the desktop icons, as it sends it.
    fn desktop_icons(visible: Option<bool>, failed: bool) -> LinkEvent {
        LinkEvent::Event(PortalEvent::DesktopIcons { visible, failed })
    }

    /// A change of the desktop icons that the service could not carry out (DESK-08, UI-SPEC E2), sent through the channel
    /// the Portal reads its events from: the Hide desktop icons checkbox of the Wallpaper page takes the state the answer
    /// carries, which is not the one that was asked for, and exactly one toast, the `Portal.Setting.SaveFailed` one, tells
    /// the user. An answer without a failure moves the checkbox and says nothing.
    #[gpui_kit::test]
    fn a_failed_change_of_the_desktop_icons_shows_the_live_state_and_one_save_failed_toast(cx: &mut TestAppContext) {
        let (app, window, events, _requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        let shown =
            |window: &mut VisualTestContext| app.read_with(window, |app, cx| app.wallpaper.read(cx).desktop_icons());
        let save_failed = |texts: &[(String, String)]| {
            texts
                .iter()
                .filter(|(key, _)| key == "Portal.Setting.SaveFailed")
                .count()
        };
        assert!(!shown(window).known(), "nothing is known before the service answers");

        // The read of the opened page: the desktop shows its icons, so the box is not ticked and nothing is said.
        i18n::test_log::start();
        events
            .try_send(desktop_icons(Some(true), false))
            .expect("the channel takes the event");
        window.run_until_parked();
        assert!(shown(window).known() && !shown(window).hidden());
        assert_eq!(toasts(window), 0, "an answer without a failure raises no toast");
        assert_eq!(save_failed(&i18n::test_log::take()), 0);

        // The user ticked the box, which asks for hidden icons, and the service could not hide them: its answer carries
        // the state the desktop is in, and the box shows that state, not the one that was asked for.
        events
            .try_send(desktop_icons(Some(true), true))
            .expect("the channel takes the event");
        window.run_until_parked();
        assert!(
            shown(window).known() && !shown(window).hidden(),
            "the icons are shown, so the box is not ticked"
        );
        assert_eq!(toasts(window), 1, "exactly one toast says the change was not made");
        assert_eq!(
            save_failed(&i18n::test_log::take()),
            1,
            "the toast carries the SaveFailed text"
        );

        // The desktop can change outside Sucrose: a failed answer that carries another state than the box holds is
        // shown as well, with its own toast.
        events
            .try_send(desktop_icons(Some(false), true))
            .expect("the channel takes the event");
        window.run_until_parked();
        assert!(shown(window).known() && shown(window).hidden());
        assert_eq!(toasts(window), 2);
    }

    /// Escape leaves the settings unless a field of the page has the keyboard (03-UI-SPEC: Back, and Escape when nothing is
    /// focused in a field, returns). The read-only Internet Agent field of the Other page keeps Escape as its Debugging
    /// Port field does: a user who clicked into the agent to select and copy it stays on the page. With the field left,
    /// Escape returns to the Library.
    #[gpui_kit::test]
    fn escape_in_the_internet_agent_field_keeps_the_other_page(cx: &mut TestAppContext) {
        use gpui_kit::Focusable as _;

        use crate::settings::{Mode, SettingsTab};

        let (app, window, _events, _requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        app.update_in(window, |app, window, cx| {
            app.set_mode(Mode::Settings(SettingsTab::Other), window, cx);
        });
        draw(window);
        let field = app.read_with(window, |app, cx| app.other.read(cx).agent_field());
        window.update(|window, cx| {
            let handle = field.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        });
        draw(window);

        window.simulate_keystrokes("escape");
        window.run_until_parked();
        assert_eq!(
            app.read_with(window, |app, _| app.mode),
            Mode::Settings(SettingsTab::Other),
            "Escape in the Internet Agent field keeps the Other page"
        );

        window.update(|window, cx| window.blur(cx));
        window.simulate_keystrokes("escape");
        window.run_until_parked();
        assert_eq!(
            app.read_with(window, |app, _| app.mode),
            Mode::Library,
            "with no field focused Escape returns to the Library"
        );
    }

    /// The Windows Slideshow and Background Image rows of the Wallpaper page (DESK-09).
    mod wallpaper_rows {
        use sucrose_ipc::portal::SettingChange;

        use super::*;

        /// How many toast texts of `key` the localization log holds.
        fn texts_of(key: &str, texts: &[(String, String)]) -> usize {
            texts.iter().filter(|(shown, _)| shown == key).count()
        }

        /// The requests the Portal sent for the settings, in order.
        fn changes(requests: &crossbeam_channel::Receiver<PortalRequest>) -> Vec<SettingChange> {
            requests
                .try_iter()
                .filter_map(|request| match request {
                    PortalRequest::Change(change) => Some(change),
                    _ => None,
                })
                .collect()
        }

        /// A Windows Slideshow change the service refused (UI-SPEC E2: the slideshow could not be turned off): the switch
        /// shows the stored value, which is off, and exactly one toast, the `Portal.Setting.SaveFailed` one, tells the
        /// user. The page is put on Windows, the one OS with a call for its slideshow.
        #[gpui_kit::test]
        fn windows_slideshow_rejected_reverts_with_toast(cx: &mut TestAppContext) {
            let (app, window, events, requests) =
                portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
            app.update_in(window, |app, _, cx| {
                app.wallpaper.update(cx, |page, _| page.as_on("windows"));
            });
            let shown = |window: &mut VisualTestContext| {
                app.read_with(window, |app, cx| app.wallpaper.read(cx).windows_slideshow())
            };
            assert!(!shown(window), "the stored value is off");

            // The user turns the switch on.
            app.read_with(window, |app, cx| app.wallpaper.read(cx).request_windows_slideshow(true));
            window.run_until_parked();
            assert_eq!(changes(&requests), [SettingChange::DisableSlideshowLive(true)]);
            assert!(
                !shown(window),
                "the switch shows the stored value until the service answers"
            );

            // The service could not turn the slideshow off and refuses the change.
            i18n::test_log::start();
            events
                .try_send(LinkEvent::Event(PortalEvent::Rejected {
                    change: SettingChange::DisableSlideshowLive(true),
                    reason: "The Windows slideshow could not be turned off.".to_owned(),
                }))
                .expect("the channel takes the event");
            window.run_until_parked();

            assert!(!shown(window), "the switch is off again");
            assert_eq!(toasts(window), 1, "exactly one toast says the change was not saved");
            assert_eq!(texts_of("Portal.Setting.SaveFailed", &i18n::test_log::take()), 1);
        }

        /// A Background Image apply that failed in the service (DESK-09): the service stores the setting as off and tells the
        /// Portal, first the new value and then the failure. The switch shows off and one toast, the
        /// `Portal.WallpaperSettingPage.BackgroundImage.Failed` one, says why; the generic save-failed toast is not used.
        #[gpui_kit::test]
        fn background_image_failure_reverts_with_toast(cx: &mut TestAppContext) {
            let (app, window, events, requests) =
                portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
            app.update_in(window, |app, _, cx| {
                app.wallpaper.update(cx, |page, _| page.as_on("windows"));
            });
            let shown = |window: &mut VisualTestContext| {
                app.read_with(window, |app, cx| app.wallpaper.read(cx).background_image())
            };
            assert!(!shown(window));

            app.read_with(window, |app, cx| app.wallpaper.read(cx).request_background_image(true));
            window.run_until_parked();
            assert_eq!(changes(&requests), [SettingChange::WallpaperBackgroundImage(true)]);

            // The service accepts the value; the switch is on.
            events
                .try_send(LinkEvent::Event(PortalEvent::Changed(
                    SettingChange::WallpaperBackgroundImage(true),
                )))
                .expect("the channel takes the event");
            window.run_until_parked();
            assert!(shown(window), "the broadcast value is shown");
            assert_eq!(toasts(window), 0);

            // The apply failed: the service sends the stored off value, then the failure.
            i18n::test_log::start();
            for event in [
                PortalEvent::Changed(SettingChange::WallpaperBackgroundImage(false)),
                PortalEvent::BackgroundImageFailed,
            ] {
                events
                    .try_send(LinkEvent::Event(event))
                    .expect("the channel takes the event");
            }
            window.run_until_parked();

            assert!(!shown(window), "the switch shows off");
            assert_eq!(toasts(window), 1, "exactly one toast");
            let log = i18n::test_log::take();
            assert_eq!(texts_of("Portal.WallpaperSettingPage.BackgroundImage.Failed", &log), 1);
            assert_eq!(texts_of("Portal.Setting.SaveFailed", &log), 0);
        }

        /// The previous picture could not be brought back when Background Image went off (UI-SPEC E6 partial): one info
        /// toast says so. A failed apply names the OS in a text of its own outside Windows.
        #[gpui_kit::test]
        fn the_lost_picture_event_shows_an_info_toast(cx: &mut TestAppContext) {
            let (app, window, events, _requests) =
                portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
            app.update_in(window, |app, _, cx| {
                app.wallpaper.update(cx, |page, _| page.as_on("macos"));
            });
            let send = |window: &mut VisualTestContext, event: PortalEvent| {
                i18n::test_log::start();
                events
                    .try_send(LinkEvent::Event(event))
                    .expect("the channel takes the event");
                window.run_until_parked();
                i18n::test_log::take()
            };

            let log = send(window, PortalEvent::BackgroundImagePreviousUnknown);
            assert_eq!(toasts(window), 1);
            assert_eq!(
                texts_of("Portal.WallpaperSettingPage.BackgroundImage.PreviousUnknown", &log),
                1
            );

            let log = send(window, PortalEvent::BackgroundImageFailed);
            assert_eq!(
                texts_of("Portal.WallpaperSettingPage.BackgroundImage.Failed.Os", &log),
                1
            );
            assert_eq!(texts_of("Portal.WallpaperSettingPage.BackgroundImage.Failed", &log), 0);
        }
    }

    /// A theme folder named as real libraries name them: random characters that say nothing to the user.
    const FOLDER: &str = "q7Zk2mXw9Lb4Rt6Yp1Vc8Nd3A";
    /// The title of the theme in [`FOLDER`].
    const TITLE: &str = "Rain at Night";

    /// A scratch library folder that holds the theme [`FOLDER`], titled [`TITLE`].
    fn scratch_library(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sucrose-portal-app-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let theme = dir.join(FOLDER);
        std::fs::create_dir_all(&theme).expect("a scratch theme folder");
        let info = format!(
            r#"{{"AppVersion":"1.0.0.0","Title":"{TITLE}","Thumbnail":"t.png","Preview":"p.gif","Type":3,"Source":"v.mp4"}}"#
        );
        std::fs::write(theme.join("SucroseInfo.json"), info).expect("the theme description");
        for file in ["t.png", "p.gif", "v.mp4"] {
            std::fs::write(theme.join(file), b"").expect("a file of the theme");
        }
        dir
    }

    /// Removes the scratch library of a test when the test ends, also when it fails.
    struct RemoveOnDrop(PathBuf);

    impl Drop for RemoveOnDrop {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    /// An import that put themes in the library shows them as cards: the library scans again after an ImportDone with at least
    /// one imported theme, and not after one without.
    #[gpui_kit::test]
    fn import_done_with_themes_reloads_the_library(cx: &mut TestAppContext) {
        const IMPORTED: &str = "Zx9Cv8Bn7Mq6Wl5Kj4Hg3Fd2S";
        let library = scratch_library("import-reload");
        let _remove = RemoveOnDrop(library.clone());
        let location = library.to_string_lossy().into_owned();
        let (app, window, _events, _requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome(&location, Vec::new())], cx);
        draw(window);
        let title_of = |window: &mut VisualTestContext, folder: &str| {
            app.read_with(window, |app, cx| app.library.read(cx).title_of(folder))
        };
        assert_eq!(
            title_of(window, FOLDER).as_deref(),
            Some(TITLE),
            "the library shows the theme it had"
        );

        // A theme arrives in the library folder the way the service's rename puts it there.
        let folder = library.join(IMPORTED);
        std::fs::create_dir_all(&folder).expect("the imported theme folder");
        let info = r#"{"AppVersion":"1.0.0.0","Title":"Imported Theme","Thumbnail":"t.png","Preview":"p.gif","Type":3,"Source":"v.mp4"}"#;
        std::fs::write(folder.join("SucroseInfo.json"), info).expect("the theme description");
        for file in ["t.png", "p.gif", "v.mp4"] {
            std::fs::write(folder.join(file), b"").expect("a file of the theme");
        }

        let import = |window: &mut VisualTestContext, imported: u32| {
            let (link, _queue) = ServiceLink::recording();
            window.update(|window, cx| {
                crate::dialogs::import::open_import(vec![PathBuf::from("C:\\Themes\\a.zip")], link, window, cx)
            });
            draw(window);
            app.update_in(window, |app, window, cx| {
                app.on_link_event(
                    LinkEvent::Event(PortalEvent::ImportRow {
                        index: 0,
                        total: 1,
                        file: "a.zip".to_owned(),
                        outcome: sucrose_ipc::portal::ImportOutcome::Running,
                    }),
                    window,
                    cx,
                );
                app.on_link_event(
                    LinkEvent::Event(PortalEvent::ImportDone { imported, total: 1 }),
                    window,
                    cx,
                );
            });
            draw(window);
        };
        import(window, 0);
        assert_eq!(
            title_of(window, IMPORTED),
            None,
            "an import without a theme scans nothing"
        );
        import(window, 1);
        assert_eq!(
            title_of(window, IMPORTED).as_deref(),
            Some("Imported Theme"),
            "an import with a theme scans the library again"
        );
    }

    /// The folder and the title the editor window shows, when it is open.
    fn editor_shows(window: &mut VisualTestContext) -> Option<(String, String)> {
        window.update(|_, cx| editor::open_now(cx).map(|(_, folder, title)| (folder, title)))
    }

    /// The Portal the tray started for Customize has only begun to scan the library when OpenEditor arrives right after
    /// the Welcome, among the early events. The editor opens when the scan has ended and is headed by the theme's title,
    /// not by the folder name.
    #[gpui_kit::test]
    fn a_tray_customize_that_arrives_with_the_welcome_heads_the_editor_with_the_title_of_the_theme(
        cx: &mut TestAppContext,
    ) {
        let library = scratch_library("early");
        let location = library.to_string_lossy().into_owned();
        let early = vec![
            LinkEvent::Connected,
            welcome(&location, vec![view(D1, Some(FOLDER))]),
            tray_customize(D1),
        ];

        let (_app, window, _events, requests) = portal_started_with(early, cx);

        assert_eq!(editor_shows(window), Some((FOLDER.to_owned(), TITLE.to_owned())));
        assert_eq!(opened(&requests), [FOLDER], "one editor, opened once");
        std::fs::remove_dir_all(library).ok();
    }

    /// The same when the window opened before the service answered: the Welcome and OpenEditor come through the channel
    /// one right after the other, and the scan the Welcome started has not ended when OpenEditor is applied.
    #[gpui_kit::test]
    fn a_tray_customize_right_after_a_late_welcome_heads_the_editor_with_the_title_of_the_theme(
        cx: &mut TestAppContext,
    ) {
        let library = scratch_library("late");
        let location = library.to_string_lossy().into_owned();
        let (_app, window, events, requests) = portal_started_with(Vec::new(), cx);

        for event in [
            LinkEvent::Connected,
            welcome(&location, vec![view(D1, Some(FOLDER))]),
            tray_customize(D1),
        ] {
            events.try_send(event).expect("the channel takes the event");
        }
        window.run_until_parked();

        assert_eq!(editor_shows(window), Some((FOLDER.to_owned(), TITLE.to_owned())));
        assert_eq!(opened(&requests), [FOLDER], "one editor, opened once");
        std::fs::remove_dir_all(library).ok();
    }

    /// A library folder that cannot be read ends its scan too: the editor still opens, headed by the folder name.
    #[gpui_kit::test]
    fn a_tray_customize_opens_the_editor_with_the_folder_name_when_the_library_cannot_be_read(cx: &mut TestAppContext) {
        let missing = std::env::temp_dir().join(format!("sucrose-portal-app-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&missing);
        let location = missing.to_string_lossy().into_owned();
        let early = vec![
            LinkEvent::Connected,
            welcome(&location, vec![view(D1, Some(FOLDER))]),
            tray_customize(D1),
        ];

        let (_app, window, _events, requests) = portal_started_with(early, cx);

        assert_eq!(editor_shows(window), Some((FOLDER.to_owned(), FOLDER.to_owned())));
        assert_eq!(opened(&requests), [FOLDER]);
    }

    /// Escape and Ctrl+F in another window of the Portal (the properties editor, the Update window) are not keys of the
    /// main window: an Escape in the editor leaves the settings page of the main window as it is.
    #[gpui_kit::test]
    fn escape_in_the_editor_window_keeps_the_settings_of_the_main_window(cx: &mut TestAppContext) {
        use crate::settings::{Mode, SettingsTab};

        let library = scratch_library("escape-editor");
        let location = library.to_string_lossy().into_owned();
        let early = vec![
            LinkEvent::Connected,
            welcome(&location, vec![view(D1, Some(FOLDER))]),
            tray_customize(D1),
        ];
        let (app, window, _events, _requests) = portal_started_with(early, cx);
        assert!(editor_shows(window).is_some(), "the editor is open");
        app.update_in(window, |app, window, cx| {
            app.set_mode(Mode::Settings(SettingsTab::General), window, cx);
        });
        draw(window);

        let editor = editor_window(window);
        window.update(|_, cx| {
            editor
                .update(cx, |_, window, cx| {
                    window.dispatch_keystroke(gpui_kit::Keystroke::parse("escape").expect("a key"), cx);
                })
                .expect("the editor window is open");
        });
        window.run_until_parked();
        assert_eq!(
            app.read_with(window, |app, _| app.mode),
            Mode::Settings(SettingsTab::General),
            "an Escape typed in the editor does not leave the main window's settings"
        );
        std::fs::remove_dir_all(library).ok();
    }

    const D9: &str = "\\\\.\\DISPLAY9";

    /// The window the test platform has as the active one.
    fn active_window(window: &mut VisualTestContext) -> Option<gpui_kit::AnyWindowHandle> {
        window.update(|_, cx| cx.active_window())
    }

    /// The editor window, which is open.
    fn editor_window(window: &mut VisualTestContext) -> gpui_kit::AnyWindowHandle {
        window
            .update(|_, cx| editor::open_now(cx))
            .expect("the editor is open")
            .0
    }

    /// Makes the Portal window the active one and takes that away again, as another application does that comes to the
    /// front: afterwards no window of the Portal is active.
    fn lose_the_foreground(window: &mut VisualTestContext) {
        window.update(|window, _| window.activate_window());
        window.run_until_parked();
        window.deactivate_window();
        assert!(!window.update(|window, _| window.is_window_active()));
        assert_eq!(active_window(window), None);
    }

    /// While the General page of a Mac shows that Sucrose may not start at login, coming back to the window (from System
    /// Settings, say) reads the startup state again, once each time; without the note, on another page or on Windows an
    /// activation sends nothing.
    #[gpui_kit::test]
    fn the_startup_state_is_read_again_when_the_window_becomes_active(cx: &mut TestAppContext) {
        let early = vec![LinkEvent::Connected, welcome("", Vec::new())];
        let (app, window, events, requests) = portal_started_with(early, cx);
        let general = app.read_with(window, |app, _| app.general.clone());
        general.update(window, |page, _| page.as_on("macos"));
        let open = |tab: SettingsTab, window: &mut VisualTestContext| {
            app.update_in(window, |app, window, cx| app.set_mode(Mode::Settings(tab), window, cx));
            window.run_until_parked();
        };
        let report = |disabled_by_os: bool, window: &mut VisualTestContext| {
            let info = StartupInfo {
                mode: StartupMode::Normal,
                entry_present: true,
                disabled_by_os,
                legacy_entry: false,
                refusal: None,
            };
            events
                .try_send(LinkEvent::Event(PortalEvent::Startup(info)))
                .expect("the app takes the event");
            window.run_until_parked();
        };
        // What the Portal sends when the window, which was in the background, becomes the active one again.
        let come_back = |window: &mut VisualTestContext| {
            lose_the_foreground(window);
            let _ = requests.try_iter().count();
            window.update(|window, _| window.activate_window());
            window.run_until_parked();
            requests.try_iter().collect::<Vec<_>>()
        };

        open(SettingsTab::General, window);
        assert_eq!(come_back(window), [], "nothing before the service answered");
        report(true, window);
        assert_eq!(come_back(window), [PortalRequest::RefreshStartup]);
        assert_eq!(come_back(window), [PortalRequest::RefreshStartup], "each time");

        report(false, window);
        assert_eq!(come_back(window), [], "the note is gone");

        report(true, window);
        open(SettingsTab::Wallpaper, window);
        assert!(
            !come_back(window).contains(&PortalRequest::RefreshStartup),
            "another page"
        );

        open(SettingsTab::General, window);
        general.update(window, |page, _| page.as_on("windows"));
        assert_eq!(
            come_back(window),
            [],
            "Windows has its Task Manager sentence and no note"
        );
    }

    /// The runtime state of a service whose monitors show `displays`.
    fn runtime_with(displays: Vec<DisplayView>) -> LinkEvent {
        let LinkEvent::Event(PortalEvent::Welcome { mut runtime, .. }) = welcome("", Vec::new()) else {
            unreachable!("welcome builds a Welcome");
        };
        runtime.displays = displays;
        LinkEvent::Event(PortalEvent::Runtime(runtime))
    }

    /// What the service tells about the permissions.
    fn permissions(causes: &[PermissionCause]) -> LinkEvent {
        LinkEvent::Event(PortalEvent::Permissions(PermissionsView {
            causes: causes.to_vec(),
        }))
    }

    /// The panes the permission banner asked for, in the test below alone.
    static BANNER_PANES: std::sync::Mutex<Vec<SettingsPane>> = std::sync::Mutex::new(Vec::new());

    /// The panes the page of a refused library folder asked for, in the test below alone.
    static FOLDER_PANES: std::sync::Mutex<Vec<SettingsPane>> = std::sync::Mutex::new(Vec::new());

    /// The page of a library folder macOS keeps from Sucrose (06-71, D-18): its buttons open Files and Folders, the
    /// General page, and scan again.
    #[gpui_kit::test]
    fn the_refused_library_page_opens_files_and_folders(cx: &mut TestAppContext) {
        // A file where the library folder belongs: listing it fails, and the handed-in rule calls that a refusal.
        let file = std::env::temp_dir().join(format!("sucrose-portal-app-refused-{}", std::process::id()));
        std::fs::write(&file, b"").expect("the file can be written");
        let location = file.to_str().expect("a UTF-8 temp path");
        let (app, window, events, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome(location, Vec::new())], cx);
        let (general, library) = app.read_with(window, |app, _| (app.general.clone(), app.library.clone()));
        general.update(window, |page, _| {
            page.set_pane_opener(|pane| {
                FOLDER_PANES.lock().expect("not poisoned").push(pane);
                Ok(())
            });
        });
        library.update(window, |view, cx| {
            view.set_refused_rule(|_| true);
            view.reload(cx);
        });
        events
            .try_send(LinkEvent::Event(PortalEvent::LibraryMaintained(MaintainReport {
                showcase_copied: 0,
                corrupt_moved: 0,
                corrupt_skipped: 0,
            })))
            .expect("the app takes the event");
        draw(window);
        let _ = requests.try_iter().count();

        let press = |name: &'static str, window: &mut VisualTestContext| {
            let at = bounds_of(name, window).center();
            window.simulate_click(at, Modifiers::none());
            draw(window);
        };
        press("library-reload", window);
        press("library-open-settings", window);
        assert_eq!(
            *FOLDER_PANES.lock().expect("not poisoned"),
            [SettingsPane::FilesAndFolders]
        );
        assert_eq!(requests.try_iter().count(), 0, "the service is asked nothing");
        press("library-change-location-button", window);
        assert_eq!(
            app.read_with(window, |app, _| app.mode),
            Mode::Settings(SettingsTab::General)
        );
        let _ = std::fs::remove_file(&file);
    }

    /// The panes the toast about the local network asked for, in the test below alone.
    static LAN_PANES: std::sync::Mutex<Vec<SettingsPane>> = std::sync::Mutex::new(Vec::new());

    /// macOS keeping the wallpaper from the local network is one warning toast with the way to the switch (06-71, D-18),
    /// also where the service tells it with the Welcome, to a Portal that connects later.
    #[gpui_kit::test]
    fn the_blocked_network_toast_opens_its_pane(cx: &mut TestAppContext) {
        crate::i18n::test_log::start();
        let (app, window, events, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        let general = app.read_with(window, |app, _| app.general.clone());
        general.update(window, |page, _| {
            page.set_pane_opener(|pane| {
                LAN_PANES.lock().expect("not poisoned").push(pane);
                Ok(())
            });
        });
        draw(window);
        assert_eq!(toasts(window), 0);
        let _ = requests.try_iter().count();

        events
            .try_send(LinkEvent::Event(PortalEvent::LocalNetworkBlocked))
            .expect("the app takes the event");
        draw(window);

        assert_eq!(toasts(window), 1);
        // The toast slides in before its button can be pressed.
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        let drawn: Vec<String> = crate::i18n::test_log::take().into_iter().map(|(key, _)| key).collect();
        for key in [
            "Portal.Permission.LocalNetwork.Denied",
            "Portal.Permission.OpenSettings",
        ] {
            assert!(drawn.iter().any(|drawn| drawn == key), "{key}: {drawn:?}");
        }
        let button = window.debug_bounds("toast-action-0").expect("Open System Settings");
        window.simulate_click(button.center(), Modifiers::none());
        window.run_until_parked();

        assert_eq!(*LAN_PANES.lock().expect("not poisoned"), [SettingsPane::LocalNetwork]);
        assert_eq!(requests.try_iter().count(), 0, "the service is asked nothing");
    }

    /// A Portal that connects while the blocked wallpaper runs is told with the events that follow its Welcome, before
    /// its window can show a toast.
    #[gpui_kit::test]
    fn a_block_told_with_the_welcome_raises_its_toast_once_the_root_exists(cx: &mut TestAppContext) {
        let early = vec![
            LinkEvent::Connected,
            welcome("", Vec::new()),
            LinkEvent::Event(PortalEvent::LocalNetworkBlocked),
        ];

        let (_app, window, _events, _requests) = portal_started_with(early, cx);

        assert_eq!(toasts(window), 1);
    }

    /// The banner about the Mac's sound stays dismissed until a theme starts that did not run before. The note of the
    /// General page says the same sentence and shows whenever the banner does not: dismissed, or the third notice.
    #[gpui_kit::test]
    fn a_dismissed_audio_banner_comes_back_with_the_next_theme(cx: &mut TestAppContext) {
        const REFUSED: &[PermissionCause] = &[PermissionCause::SystemAudioDenied];
        let rain = || vec![view(D1, Some("rain"))];
        let early = vec![LinkEvent::Connected, welcome("", rain())];
        let (app, window, events, requests) = portal_started_with(early, cx);
        let general = app.read_with(window, |app, _| app.general.clone());
        general.update(window, |page, _| {
            page.as_on("macos");
            page.set_pane_opener(|pane| {
                BANNER_PANES.lock().expect("not poisoned").push(pane);
                Ok(())
            });
        });
        let send = |event: LinkEvent, window: &mut VisualTestContext| {
            events.try_send(event).expect("the app takes the event");
            draw(window);
        };
        app.update_in(window, |app, window, cx| {
            app.set_mode(Mode::Settings(SettingsTab::General), window, cx);
        });
        let shown = |window: &mut VisualTestContext| {
            ["permission-banner", "sound-audio-note"].map(|name| window.debug_bounds(name).is_some())
        };
        const BANNER: [bool; 2] = [true, false];
        const NOTE: [bool; 2] = [false, true];
        const NEITHER: [bool; 2] = [false, false];
        let press = |name: &'static str, window: &mut VisualTestContext| {
            let at = bounds_of(name, window).center();
            window.simulate_click(at, Modifiers::none());
            draw(window);
        };

        draw(window);
        assert_eq!(shown(window), NEITHER, "no cause");
        send(permissions(REFUSED), window);
        assert_eq!(shown(window), BANNER, "the sentence stands once");
        let _ = requests.try_iter().count();

        press("permission-banner-button", window);
        assert_eq!(*BANNER_PANES.lock().expect("not poisoned"), [SettingsPane::SystemAudio]);
        assert_eq!(shown(window), BANNER, "opening System Settings changes nothing");

        press("permission-banner-dismiss", window);
        assert_eq!(shown(window), NOTE, "dismissed");
        assert_eq!(
            requests.try_iter().count(),
            0,
            "neither button asks the service anything"
        );
        // The same theme still runs, and the service tells the cause again: it stays dismissed.
        send(runtime_with(rain()), window);
        send(permissions(REFUSED), window);
        assert_eq!(shown(window), NOTE);
        // The next theme starts.
        send(runtime_with(vec![view(D1, Some("snow"))]), window);
        assert_eq!(shown(window), BANNER, "the next theme shows it again");

        press("permission-banner-dismiss", window);
        send(runtime_with(vec![view(D1, None)]), window);
        assert_eq!(shown(window), NOTE, "a theme that ended is no theme that starts");
        send(runtime_with(vec![view(D1, Some("snow"))]), window);
        assert_eq!(shown(window), BANNER, "it did not run before");

        // Two notices are there: the permission would be the third banner. Its note stands in.
        send(
            LinkEvent::Event(PortalEvent::Notices(NoticesView {
                service: Some(ServiceNoticeView { report_saved: false }),
                monitors: vec!["DISPLAY1".to_owned()],
            })),
            window,
        );
        assert_eq!(shown(window), NOTE, "never the third");

        send(LinkEvent::Event(PortalEvent::Notices(NoticesView::default())), window);
        assert_eq!(shown(window), BANNER);
        send(permissions(&[]), window);
        assert_eq!(shown(window), NEITHER, "the cause is gone");

        // A new connection starts with nothing told: a cause of the old service is not shown.
        send(permissions(REFUSED), window);
        send(welcome("", rain()), window);
        assert_eq!(shown(window), NEITHER);
    }

    /// The panes the buttons of the notes asked for, in the test below alone.
    static NOTE_PANES: std::sync::Mutex<Vec<SettingsPane>> = std::sync::Mutex::new(Vec::new());

    /// The button of the offer about Accessibility is one for the three pages: its first press with a connected service
    /// raises macOS's question through the service, every other one opens the pane. A press without the service opens
    /// the pane and is not the first.
    #[gpui_kit::test]
    fn the_first_press_asks_macos_and_the_next_opens_the_pane(cx: &mut TestAppContext) {
        let early = vec![LinkEvent::Connected, welcome("", Vec::new())];
        let (app, window, events, requests) = portal_started_with(early, cx);
        window.simulate_resize(size(px(1200.), px(4000.)));
        app.update_in(window, |app, _, cx| {
            app.general.update(cx, |page, _| {
                page.as_on("macos");
                page.set_pane_opener(|pane| {
                    NOTE_PANES.lock().expect("not poisoned").push(pane);
                    Ok(())
                });
            });
            app.wallpaper.update(cx, |page, _| page.as_on("macos"));
            app.performance.update(cx, |page, _| page.as_on("macos"));
        });
        let send = |event: LinkEvent, window: &mut VisualTestContext| {
            events.try_send(event).expect("the app takes the event");
            draw(window);
        };
        // Opens the page of `tab`, presses the button marked `name` and returns what was opened and asked by that.
        let press = |tab: SettingsTab, name: &'static str, window: &mut VisualTestContext| {
            app.update_in(window, |app, window, cx| app.set_mode(Mode::Settings(tab), window, cx));
            draw(window);
            let at = bounds_of(name, window).center();
            NOTE_PANES.lock().expect("not poisoned").clear();
            let _ = requests.try_iter().count();
            window.simulate_click(at, Modifiers::none());
            draw(window);
            let asked = requests
                .try_iter()
                .filter(|request| *request == PortalRequest::AskAccessibility)
                .count();
            (NOTE_PANES.lock().expect("not poisoned").clone(), asked)
        };
        let general = (SettingsTab::General, "general-accessibility-note-button");
        let wallpaper = (SettingsTab::Wallpaper, "wallpaper-accessibility-note-button");
        let performance = (SettingsTab::Performance, "performance-accessibility-note-button");
        let opened = (vec![SettingsPane::Accessibility], 0);

        let missing = [PermissionCause::AccessibilityMissing];
        send(permissions(&missing), window);
        send(LinkEvent::Lost { attempt: 1 }, window);
        assert_eq!(press(general.0, general.1, window), opened, "without the service");
        send(LinkEvent::Connected, window);
        assert_eq!(
            press(wallpaper.0, wallpaper.1, window),
            (vec![], 1),
            "the first with it asks"
        );
        for (tab, name) in [wallpaper, general, performance] {
            assert_eq!(press(tab, name, window), opened, "{tab:?}: every later one");
        }
        // A new connection in the same run asks no second time.
        send(welcome("", Vec::new()), window);
        send(permissions(&missing), window);
        assert_eq!(press(performance.0, performance.1, window), opened);

        // The other notes' buttons open their panes and ask nothing.
        send(
            LinkEvent::Event(PortalEvent::Changed(SettingChange::InputType(InputType::MouseKeyboard))),
            window,
        );
        send(
            permissions(&[PermissionCause::InputMonitoringDenied, PermissionCause::RevealDesktop]),
            window,
        );
        assert_eq!(
            press(SettingsTab::Wallpaper, "wallpaper-input-monitoring-note-button", window),
            (vec![SettingsPane::InputMonitoring], 0)
        );
        assert_eq!(
            press(SettingsTab::Wallpaper, "wallpaper-reveal-note-button", window),
            (vec![SettingsPane::DesktopAndDock], 0)
        );
    }

    /// A method that brings the keyboard in has the permissions read again once the service answered the change, where
    /// it tells them at all (macOS); nothing else of a change does, and nothing polls.
    #[gpui_kit::test]
    fn a_method_that_brings_the_keyboard_in_reads_the_permissions_again(cx: &mut TestAppContext) {
        let early = vec![LinkEvent::Connected, welcome("", Vec::new())];
        let (_app, window, events, requests) = portal_started_with(early, cx);
        let choose = |method: InputType, window: &mut VisualTestContext| {
            events
                .try_send(LinkEvent::Event(PortalEvent::Changed(SettingChange::InputType(method))))
                .expect("the app takes the event");
            window.run_until_parked();
            requests
                .try_iter()
                .filter(|request| *request == PortalRequest::ReadPermissions)
                .count()
        };
        let _ = choose(InputType::OnlyMouse, window);
        assert_eq!(choose(InputType::MouseKeyboard, window), 0, "nothing was told");
        let _ = choose(InputType::OnlyMouse, window);
        events.try_send(permissions(&[])).expect("the app takes the event");
        window.run_until_parked();
        assert_eq!(choose(InputType::MouseKeyboard, window), 1);
        assert_eq!(choose(InputType::OnlyKeyboard, window), 0, "it was in already");
        assert_eq!(choose(InputType::Close, window), 0);
        assert_eq!(choose(InputType::OnlyKeyboard, window), 1);
        assert_eq!(choose(InputType::OnlyMouse, window), 0);
    }

    /// Once the service has told the permissions (macOS alone does), each activation of the window asks for a new look,
    /// on whichever page and whether or not a cause holds.
    #[gpui_kit::test]
    fn coming_back_to_the_window_reads_the_permissions_once_the_service_told_them(cx: &mut TestAppContext) {
        let early = vec![LinkEvent::Connected, welcome("", Vec::new())];
        let (app, window, events, requests) = portal_started_with(early, cx);
        let open = |mode: Mode, window: &mut VisualTestContext| {
            app.update_in(window, |app, window, cx| app.set_mode(mode, window, cx));
            window.run_until_parked();
        };
        let send = |event: LinkEvent, window: &mut VisualTestContext| {
            events.try_send(event).expect("the app takes the event");
            window.run_until_parked();
        };
        let looks = |requests: &crossbeam_channel::Receiver<PortalRequest>| {
            requests
                .try_iter()
                .filter(|request| *request == PortalRequest::ReadPermissions)
                .count()
        };
        // How many new looks coming back to the window asks for.
        let come_back = |window: &mut VisualTestContext| {
            lose_the_foreground(window);
            let _ = requests.try_iter().count();
            window.update(|window, _| window.activate_window());
            window.run_until_parked();
            looks(&requests)
        };

        for mode in [Mode::Library, Mode::Settings(SettingsTab::General)] {
            open(mode, window);
            assert_eq!(come_back(window), 0, "{mode:?}: nothing before the service told");
        }
        for causes in [&[][..], &[PermissionCause::SystemAudioDenied][..]] {
            let _ = requests.try_iter().count();
            send(permissions(causes), window);
            assert_eq!(looks(&requests), 0, "{causes:?}: nothing without an activation");
            for mode in [Mode::Library, Mode::Settings(SettingsTab::General)] {
                open(mode, window);
                assert_eq!(come_back(window), 1, "{causes:?} {mode:?}");
                assert_eq!(come_back(window), 1, "{causes:?} {mode:?}: each time");
            }
        }
        // A new connection: nothing until that service told.
        send(welcome("", Vec::new()), window);
        assert_eq!(come_back(window), 0);
    }

    /// A choice in the tray menu is the user's own action, made while the menu's window (the service's) is the active
    /// one and the Portal's is not: the editor comes to the front all the same, when it opens and when it is open already
    /// behind other windows.
    #[gpui_kit::test]
    fn a_tray_customize_brings_the_editor_forward_while_the_portal_window_is_not_active(cx: &mut TestAppContext) {
        let early = vec![
            LinkEvent::Connected,
            welcome("", vec![view(D1, Some("rain")), view(D9, Some("snow"))]),
        ];
        let (_app, window, events, _requests) = portal_started_with(early, cx);
        lose_the_foreground(window);

        events
            .try_send(tray_customize(D1))
            .expect("the channel takes the event");
        window.run_until_parked();

        let editor = editor_window(window);
        assert_eq!(
            active_window(window),
            Some(editor),
            "the new editor is the active window"
        );

        lose_the_foreground(window);
        events
            .try_send(tray_customize(D9))
            .expect("the channel takes the event");
        window.run_until_parked();

        assert_eq!(editor_shows(window).map(|(folder, _)| folder).as_deref(), Some("snow"));
        assert_eq!(
            active_window(window),
            Some(editor),
            "the editor that was open already came forward"
        );
    }

    /// The editor a held tray Customize opens once the library is scanned comes forward as well.
    #[gpui_kit::test]
    fn a_tray_customize_that_waited_for_the_library_scan_brings_the_editor_forward(cx: &mut TestAppContext) {
        let early = vec![
            LinkEvent::Connected,
            welcome("", vec![view(D1, Some("rain"))]),
            tray_customize(D1),
        ];

        let (_app, window, _events, _requests) = portal_started_with(early, cx);

        assert_eq!(active_window(window), Some(editor_window(window)));
    }

    /// Customize on a card keeps its rule: the editor takes the keyboard only when the Portal's window has it, so a Portal
    /// started without focus opens, and shows again, an editor that stays behind.
    #[gpui_kit::test]
    fn a_card_customize_leaves_the_editor_behind_while_the_portal_window_is_not_active(cx: &mut TestAppContext) {
        let early = vec![LinkEvent::Connected, welcome("", Vec::new())];
        let (app, window, _events, _requests) = portal_started_with(early, cx);
        let library = app.read_with(window, |app, _| app.library.clone());
        let customize = |folder: &str, window: &mut VisualTestContext| {
            library.update(window, |_, cx| cx.emit(Customize(folder.to_owned())));
            window.run_until_parked();
        };

        customize("rain", window);

        let editor = editor_window(window);
        assert_eq!(active_window(window), None, "a new editor stays behind");
        customize("snow", window);
        assert_eq!(editor_shows(window).map(|(folder, _)| folder).as_deref(), Some("snow"));
        assert_eq!(active_window(window), None, "the open editor stays behind");

        // With the keyboard in the Portal's window the open editor comes forward, as before.
        window.update(|window, _| window.activate_window());
        window.run_until_parked();
        customize("rain", window);
        assert_eq!(active_window(window), Some(editor));
    }

    /// Whether the app still treats its main window as one the user has not seen.
    fn unseen(window: &mut VisualTestContext) -> bool {
        window.update(|_, cx| cx.try_global::<UnseenWindow>().is_some())
    }

    /// The editor window closes through its own close path (hidden first, removed a moment later).
    fn close_the_editor(window: &mut VisualTestContext) {
        let editor = editor_window(window);
        editor
            .update(window, |_, editor_window, cx| {
                crate::close::close_window(editor_window, cx)
            })
            .expect("the editor window is open");
        window.executor().advance_clock(HIDDEN_BEFORE_CLOSE);
        window.run_until_parked();
    }

    /// The Portal's quit rule, as the close handler of `main` asks it.
    fn quits(window: &mut VisualTestContext) -> bool {
        window.update(|_, cx| should_quit(cx))
    }

    /// The tracer of the editor-only start: the tray started the Portal for Customize, the Welcome and OpenEditor are among
    /// the early events, the window is opened hidden. The editor opens, the main window is never shown, no tray hint is
    /// opened for it, and the Portal ends when the editor has closed.
    #[gpui_kit::test]
    fn editor_only_start_opens_the_editor_never_shows_the_window_and_ends_with_the_editor(cx: &mut TestAppContext) {
        let library = scratch_library("editor-only");
        let location = library.to_string_lossy().into_owned();
        let early = vec![
            LinkEvent::Connected,
            welcome(&location, vec![view(D1, Some(FOLDER))]),
            tray_customize(D1),
        ];

        let (app, window, _events, requests) = portal_started(early, true, cx);

        assert_eq!(editor_shows(window), Some((FOLDER.to_owned(), TITLE.to_owned())));
        assert_eq!(opened(&requests), [FOLDER]);
        assert!(unseen(window), "the main window was never shown");
        assert!(app.read_with(window, |app, _| app.hidden));
        assert!(!quits(window), "the editor is open");

        close_the_editor(window);

        assert!(window.windows().len() == 1, "only the hidden main window is left");
        assert!(quits(window), "the Portal ends with its editor");
        // The hint of UI-05 is on and the tray is visible, yet the window the user never saw gives no hint.
        let hint_on = app.read_with(window, |app, _| {
            app.settings.as_ref().is_some_and(|settings| settings.hint_tray_icon)
                && app.runtime.as_ref().is_some_and(|runtime| runtime.tray_visible)
        });
        assert!(hint_on, "the settings ask for the hint");
        assert!(
            !window.update(|window, cx| window.has_active_dialog(cx)),
            "no hint dialog"
        );
        assert!(!app.read_with(window, |app, _| app.tray_hint_shown));
        std::fs::remove_dir_all(library).ok();
    }

    fn update_view(stage: UpdateStage) -> LinkEvent {
        LinkEvent::Event(PortalEvent::UpdateState(UpdateView {
            stage,
            version: None,
            done: 0,
            total: 0,
            failure: None,
            manual: true,
        }))
    }

    fn update_focus() -> LinkEvent {
        LinkEvent::Event(PortalEvent::Focus {
            page: Some(PortalPage::Update),
        })
    }

    /// How many checks the Portal asked for so far.
    fn checks_asked(requests: &crossbeam_channel::Receiver<PortalRequest>) -> usize {
        requests
            .try_iter()
            .filter(|request| matches!(request, PortalRequest::CheckForUpdates))
            .count()
    }

    /// The tray's Check for Updates with the Portal open: the service started the check and sends its state before the Focus, so the
    /// dialog shows it and nothing is asked again (the "update check already running" line of 05-98, 05-99 and the 2026-12-16 re-run).
    #[gpui_kit::test]
    fn update_focus_for_the_services_own_check_asks_for_none(cx: &mut TestAppContext) {
        let (_app, window, events, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        let _ = checks_asked(&requests);

        events
            .try_send(update_view(UpdateStage::Checking))
            .expect("the channel takes the event");
        events.try_send(update_focus()).expect("the channel takes the event");
        window.run_until_parked();

        assert!(
            window.update(|window, cx| window.has_active_dialog(cx)),
            "the Update dialog is open"
        );
        assert_eq!(
            checks_asked(&requests),
            0,
            "the service's own check is shown, not asked for again"
        );
        events
            .try_send(update_view(UpdateStage::UpToDate))
            .expect("the channel takes the event");
        window.run_until_parked();
        assert_eq!(checks_asked(&requests), 0);
    }

    /// An `UpdateWindow` started while this Portal is open hands its Focus over and no check of the service runs: the Portal asks.
    #[gpui_kit::test]
    fn update_focus_from_a_launcher_asks_for_one_check(cx: &mut TestAppContext) {
        let (_app, window, events, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        let _ = checks_asked(&requests);

        events.try_send(update_focus()).expect("the channel takes the event");
        window.run_until_parked();

        assert!(
            window.update(|window, cx| window.has_active_dialog(cx)),
            "the Update dialog is open"
        );
        assert_eq!(checks_asked(&requests), 1);
    }

    /// A finished check is over: a Focus after it is a new ask.
    #[gpui_kit::test]
    fn update_focus_after_a_finished_check_asks_for_one(cx: &mut TestAppContext) {
        let (_app, window, events, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        let _ = checks_asked(&requests);

        events
            .try_send(update_view(UpdateStage::UpToDate))
            .expect("the channel takes the event");
        events.try_send(update_focus()).expect("the channel takes the event");
        window.run_until_parked();

        assert_eq!(checks_asked(&requests), 1);
    }

    /// A running state kept from an earlier service connection is not the current one.
    #[gpui_kit::test]
    fn update_focus_after_a_new_welcome_asks_for_one(cx: &mut TestAppContext) {
        let (_app, window, events, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        let _ = checks_asked(&requests);

        events
            .try_send(update_view(UpdateStage::Downloading))
            .expect("the channel takes the event");
        events
            .try_send(welcome("", Vec::new()))
            .expect("the channel takes the event");
        events.try_send(update_focus()).expect("the channel takes the event");
        window.run_until_parked();

        assert_eq!(checks_asked(&requests), 1);
    }

    /// A Portal that was not started hidden never has the unseen state, and its editor closing keeps the Portal.
    #[gpui_kit::test]
    fn editor_only_is_not_in_force_for_a_shown_portal(cx: &mut TestAppContext) {
        let early = vec![
            LinkEvent::Connected,
            welcome("", vec![view(D1, Some("rain"))]),
            tray_customize(D1),
        ];

        let (_app, window, _events, _requests) = portal_started(early, false, cx);
        assert!(!unseen(window));
        assert!(!quits(window));
        close_the_editor(window);

        assert!(!quits(window), "the Portal window is open");
        assert_eq!(window.windows().len(), 1);
    }

    /// A Focus event shows the window (the tray's Open, a Settings page, a launcher start), after which the Portal is a normal
    /// one: closing the editor leaves it running.
    fn focus_shows_the_hidden_window(page: Option<PortalPage>, cx: &mut TestAppContext) {
        let early = vec![
            LinkEvent::Connected,
            welcome("", vec![view(D1, Some("rain"))]),
            tray_customize(D1),
        ];
        let (app, window, events, _requests) = portal_started(early, true, cx);
        assert!(unseen(window));

        events
            .try_send(LinkEvent::Event(PortalEvent::Focus { page }))
            .expect("the channel takes the event");
        window.run_until_parked();

        assert!(!unseen(window), "the window is shown");
        assert!(!app.read_with(window, |app, _| app.hidden));
        if let Some(page) = page {
            assert_eq!(app.read_with(window, |app, _| app.mode), super::Mode::from_page(page));
        }
        close_the_editor(window);
        assert!(!quits(window), "a shown Portal stays when the editor closes");
        assert_eq!(window.windows().len(), 1);
    }

    #[gpui_kit::test]
    fn editor_only_focus_without_a_page_shows_the_window_and_keeps_it_after_the_editor_closes(cx: &mut TestAppContext) {
        focus_shows_the_hidden_window(None, cx);
    }

    #[gpui_kit::test]
    fn editor_only_focus_with_a_page_shows_that_page_and_keeps_the_window_after_the_editor_closes(
        cx: &mut TestAppContext,
    ) {
        focus_shows_the_hidden_window(Some(PortalPage::Wallpaper), cx);
    }

    /// A monitor without a theme has nothing for the editor: the window is shown, with the toast that says so.
    #[gpui_kit::test]
    fn editor_only_for_a_monitor_without_a_theme_shows_the_window_and_the_toast_once(cx: &mut TestAppContext) {
        let early = vec![
            LinkEvent::Connected,
            welcome("", vec![view(D1, None)]),
            tray_customize(D1),
        ];

        let (_app, window, _events, requests) = portal_started(early, true, cx);

        assert!(!unseen(window), "the window is shown");
        assert_eq!(toasts(window), 1, "the no-settings toast");
        assert!(opened(&requests).is_empty());
        assert_eq!(editor_shows(window), None);
    }

    /// No editor request within EDITOR_REQUEST_WAIT: the window is shown rather than staying an invisible process.
    #[gpui_kit::test]
    fn editor_only_without_a_request_shows_the_window_after_the_wait(cx: &mut TestAppContext) {
        let early = vec![LinkEvent::Connected, welcome("", vec![view(D1, Some("rain"))])];
        let (app, window, _events, _requests) = portal_started(early, true, cx);
        assert!(unseen(window));

        window
            .executor()
            .advance_clock(EDITOR_REQUEST_WAIT - Duration::from_millis(1));
        window.run_until_parked();
        assert!(unseen(window), "not before the wait is over");

        window.executor().advance_clock(Duration::from_millis(1));
        window.run_until_parked();
        assert!(!unseen(window), "no request came");
        assert!(!app.read_with(window, |app, _| app.hidden));
    }

    /// An editor request that arrived (also one that waits for the library scan) keeps the window hidden past the wait.
    #[gpui_kit::test]
    fn editor_only_with_a_request_stays_hidden_past_the_wait(cx: &mut TestAppContext) {
        let early = vec![
            LinkEvent::Connected,
            welcome("", vec![view(D1, Some("rain"))]),
            tray_customize(D1),
        ];
        let (_app, window, _events, _requests) = portal_started(early, true, cx);

        window.executor().advance_clock(EDITOR_REQUEST_WAIT * 2);
        window.run_until_parked();

        assert!(unseen(window), "the editor is the request");
        assert!(editor_shows(window).is_some());
    }

    /// The request that comes through the channel after the window opened (a late Welcome) is a request as well.
    #[gpui_kit::test]
    fn editor_only_with_a_late_request_stays_hidden_past_the_wait(cx: &mut TestAppContext) {
        let (_app, window, events, _requests) = portal_started(Vec::new(), true, cx);

        for event in [
            LinkEvent::Connected,
            welcome("", vec![view(D1, Some("rain"))]),
            tray_customize(D1),
        ] {
            events.try_send(event).expect("the channel takes the event");
        }
        window.run_until_parked();
        window.executor().advance_clock(EDITOR_REQUEST_WAIT * 2);
        window.run_until_parked();

        assert!(unseen(window));
        assert!(editor_shows(window).is_some());
    }

    #[gpui_kit::test]
    fn a_close_request_without_the_tray_hint_keeps_the_portal_window_from_being_destroyed(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(crate::theme::install);
        let (link, _queue) = ServiceLink::recording();
        let (_sender, events) = async_channel::bounded(1);
        let (_, window) = cx.add_window_view(move |window, cx| {
            let app =
                cx.new(|cx| PortalApp::new(PortalPage::Library, link, false, false, Vec::new(), events, window, cx));
            gpui_kit::base::Root::new(app, window, cx)
        });

        assert!(!window.simulate_close(), "the OS must not destroy the window");
        window.executor().advance_clock(HIDDEN_BEFORE_CLOSE);
        window.run_until_parked();

        // The Portal quits with the window alive (the test platform has no process to end).
        assert_eq!(
            window.windows().len(),
            1,
            "the window is not destroyed while the app runs"
        );
    }

    /// The title bar mirrors as a whole, as the legacy one did: in a right-to-left language the caption buttons are at the
    /// left (gpui-component draws them there) and the window title is at the start edge, the right, not beside the
    /// buttons. It keeps the padding of the bar there and does not end at the very edge of the window, which is what the
    /// component alone gives on macOS (read in its source; this test runs there in CI only).
    #[gpui_kit::test]
    fn rtl_title_bar_puts_the_title_at_the_start_edge(cx: &mut TestAppContext) {
        let (_app, window, _events) = portal_before_the_welcome("EN", cx);
        let (title, gear) = (
            bounds_of("window-title", window),
            bounds_of("header-settings-gear", window),
        );
        assert!(
            f32::from(title.left()) <= TITLE_EDGE,
            "English: the title starts at the left edge: {title:?}"
        );
        assert!(
            title.right() <= gear.left(),
            "English: the title {title:?} is left of the gear {gear:?}"
        );
        for code in ["AR", "HE"] {
            let (_app, window, _events) = portal_before_the_welcome(code, cx);
            let (title, gear) = (
                bounds_of("window-title", window),
                bounds_of("header-settings-gear", window),
            );
            let inset = WIDTH - f32::from(title.right());
            assert!(
                (TITLE_INSET..=TITLE_EDGE).contains(&inset),
                "{code}: the title ends at the right edge, at least {TITLE_INSET} px inside it: {title:?}"
            );
            assert!(
                gear.right() <= title.left(),
                "{code}: the title {title:?} is right of the gear {gear:?}"
            );
        }
    }

    #[test]
    fn app_dwm_result_text_names_each_outcome() {
        assert_eq!(dwm_result_text(None), "skipped");
        assert_eq!(dwm_result_text(Some(&Ok(()))), "0x00000000");
        let refused = Err(PlatformError::Os {
            context: "x",
            code: -2_147_024_809,
        });
        assert_eq!(dwm_result_text(Some(&refused)), "0x80070057");
        let unsupported = Err(PlatformError::Unsupported("window backdrop"));
        assert_eq!(
            dwm_result_text(Some(&unsupported)),
            PlatformError::Unsupported("window backdrop").to_string()
        );
    }

    /// A per-process scratch folder for the files a drop test drops; it is removed when it goes out of scope.
    struct DropFiles {
        root: PathBuf,
    }

    impl DropFiles {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("sucrose-portal-drop-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).expect("a scratch folder");
            Self { root }
        }

        fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.root.join(name);
            std::fs::write(&path, bytes).expect("a scratch file");
            path
        }
    }

    impl Drop for DropFiles {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.root).ok();
        }
    }

    /// A point over the content area of the library page.
    fn over_the_library() -> gpui_kit::Point<Pixels> {
        gpui_kit::point(px(400.), px(400.))
    }

    /// A drag with `paths` enters the window at `at` (GPUI's in-process test platform events; nothing reaches the OS).
    fn drag_enters(window: &mut VisualTestContext, paths: &[PathBuf], at: gpui_kit::Point<Pixels>) {
        window.simulate_event(gpui_kit::FileDropEvent::Entered {
            position: at,
            paths: gpui_kit::ExternalPaths(paths.iter().cloned().collect()),
        });
        draw(window);
    }

    /// The drag leaves the window and the session ends.
    fn drag_leaves(window: &mut VisualTestContext) {
        window.simulate_event(gpui_kit::FileDropEvent::Exited);
        window.simulate_event(gpui_kit::FileDropEvent::Ended);
        draw(window);
    }

    /// `paths` are dropped at `at`: enter, submit, leave.
    fn drop_files(window: &mut VisualTestContext, paths: &[PathBuf], at: gpui_kit::Point<Pixels>) {
        window.simulate_event(gpui_kit::FileDropEvent::Entered {
            position: at,
            paths: gpui_kit::ExternalPaths(paths.iter().cloned().collect()),
        });
        window.simulate_event(gpui_kit::FileDropEvent::Submit { position: at });
        window.simulate_event(gpui_kit::FileDropEvent::Exited);
        window.simulate_event(gpui_kit::FileDropEvent::Ended);
        draw(window);
    }

    fn create_form(window: &mut VisualTestContext) -> Option<gpui_kit::Entity<crate::dialogs::create::CreateDialog>> {
        window.update(|_, cx| crate::dialogs::create::open_form(cx))
    }

    fn import_requests(requests: &crossbeam_channel::Receiver<PortalRequest>) -> Vec<Vec<String>> {
        requests
            .try_iter()
            .filter_map(|request| match request {
                PortalRequest::ImportThemes { paths } => Some(paths),
                _ => None,
            })
            .collect()
    }

    /// The overlay covers the content area while a drag with files is over the window on the Library page, and not the header; it is
    /// gone when the drag leaves, absent on the Store page and while a modal dialog is open.
    #[gpui_kit::test]
    fn drop_overlay_shows_on_the_library_page_only_and_hides_on_leave(cx: &mut TestAppContext) {
        let files = DropFiles::new("overlay");
        let gif = files.file("a.gif", b"gif");
        let (_app, window, _events, _requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        draw(window);
        assert!(window.debug_bounds("drop-overlay").is_none(), "no drag, no overlay");

        drag_enters(window, std::slice::from_ref(&gif), over_the_library());
        let overlay = bounds_of("drop-overlay", window);
        let header = bounds_of("header-library-tab", window);
        assert!(
            overlay.top() >= header.bottom(),
            "the layer covers the content area and not the header: {overlay:?} {header:?}"
        );
        let outline = bounds_of("drop-outline", window);
        assert!(
            (f32::from(outline.left() - overlay.left()) - 8.0).abs() < 0.5
                && (f32::from(overlay.right() - outline.right()) - 8.0).abs() < 0.5
                && (f32::from(outline.top() - overlay.top()) - 8.0).abs() < 0.5
                && (f32::from(overlay.bottom() - outline.bottom()) - 8.0).abs() < 0.5,
            "the outline is inset 8 px: {outline:?} in {overlay:?}"
        );
        assert!(window.debug_bounds("drop-title").is_some() && window.debug_bounds("drop-body").is_some());
        assert!(window.debug_bounds("drop-disconnected").is_none());
        let (title, body) = (bounds_of("drop-title", window), bounds_of("drop-body", window));
        assert!(
            outline.left() <= title.left() && title.right() <= outline.right() && body.right() <= outline.right(),
            "the texts wrap inside the outline: {outline:?} {title:?} {body:?}"
        );
        // The pointer over the header is still a drag over the window: the layer stays.
        drag_enters(window, std::slice::from_ref(&gif), gpui_kit::point(px(400.), px(20.)));
        assert!(window.debug_bounds("drop-overlay").is_some());

        drag_leaves(window);
        assert!(
            window.debug_bounds("drop-overlay").is_none(),
            "the drag left: no overlay"
        );

        // A modal dialog is open: the layer does not show.
        let (link, _queue) = ServiceLink::recording();
        window.update(|window, cx| crate::dialogs::create::open_create(link, window, cx));
        draw(window);
        drag_enters(window, std::slice::from_ref(&gif), over_the_library());
        assert!(
            window.debug_bounds("drop-overlay").is_none(),
            "a dialog is modal: no overlay over it"
        );
        drag_leaves(window);
        window.update(|window, cx| window.close_dialog(cx));
        draw(window);

        // The Store page has no overlay.
        let tab = bounds_of("header-store-tab", window);
        window.simulate_click(tab.center(), Modifiers::none());
        draw(window);
        drag_enters(window, std::slice::from_ref(&gif), over_the_library());
        assert!(
            window.debug_bounds("drop-overlay").is_none(),
            "the Store page has no overlay"
        );
        drag_leaves(window);
        let tab = bounds_of("header-library-tab", window);
        window.simulate_click(tab.center(), Modifiers::none());
        draw(window);
        drag_enters(window, std::slice::from_ref(&gif), over_the_library());
        assert!(
            window.debug_bounds("drop-overlay").is_some(),
            "back on the Library page the overlay shows"
        );
        drag_leaves(window);
    }

    /// Without the service the overlay says so and the drop does nothing.
    #[gpui_kit::test]
    fn drop_while_disconnected_shows_the_line_and_does_nothing(cx: &mut TestAppContext) {
        let files = DropFiles::new("disconnected");
        let gif = files.file("a.gif", b"gif");
        let zip = files.file("a.zip", b"zip");
        let (_app, window, _events, requests) = portal_started_with(vec![welcome("", Vec::new())], cx);
        draw(window);
        let _ = requests.try_iter().count();
        drag_enters(window, std::slice::from_ref(&gif), over_the_library());
        assert!(window.debug_bounds("drop-overlay").is_some());
        assert!(
            window.debug_bounds("drop-disconnected").is_some(),
            "the disconnected line shows"
        );
        assert!(window.debug_bounds("drop-title").is_none() && window.debug_bounds("drop-body").is_none());
        drag_leaves(window);

        for paths in [vec![gif], vec![zip.clone(), zip]] {
            drop_files(window, &paths, over_the_library());
            assert!(create_form(window).is_none(), "no Create Theme dialog opened");
            assert!(
                !window.update(|window, cx| window.has_active_dialog(cx)),
                "no dialog opened"
            );
            assert!(import_requests(&requests).is_empty(), "nothing was sent to the service");
        }
        assert!(window.debug_bounds("drop-overlay").is_none());
    }

    /// One GIF opens Create Theme at step 2 with the file chosen and the legacy title and description.
    #[gpui_kit::test]
    fn drop_of_one_gif_opens_create_at_step_two_with_the_file_and_the_prefills(cx: &mut TestAppContext) {
        let files = DropFiles::new("gif");
        let gif = files.file("Moving Picture.gif", &[7_u8; 512]);
        let (_app, window, _events, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        draw(window);
        let _ = requests.try_iter().count();

        drop_files(window, std::slice::from_ref(&gif), over_the_library());
        let form = create_form(window).expect("Create Theme is open");
        assert_eq!(
            form.read_with(window, |form, _| form.step()),
            crate::dialogs::create::CreateStep::Form(WallpaperType::Gif)
        );
        let values = window.update(|_, cx| form.read(cx).values(cx));
        assert_eq!(values.source, gif.to_string_lossy());
        assert_eq!(values.title, "Moving Picture");
        assert_eq!(values.description, "Moving Picture - Gif Wallpaper");
        assert!(import_requests(&requests).is_empty(), "nothing is imported");
        assert!(
            window.debug_bounds("drop-overlay").is_none(),
            "the drop ended the overlay"
        );

        // A drop while Create Theme is open is refused: the dialog is modal and keeps what it has.
        let page = files.file("index.html", b"<html></html>");
        drop_files(window, &[page], over_the_library());
        let values = window.update(|_, cx| form.read(cx).values(cx));
        assert_eq!(
            values.source,
            gif.to_string_lossy(),
            "the open dialog is left as it was"
        );
        window.update(|window, cx| window.close_dialog(cx));
        draw(window);

        // A video, a page and a program open their own form with the legacy texts.
        for (name, kind, description) in [
            (
                "Holiday Clip.MP4",
                WallpaperType::Video,
                "Holiday Clip - Video Wallpaper",
            ),
            ("Home.html", WallpaperType::Web, "Home - Web Wallpaper"),
            ("Tool.exe", WallpaperType::Application, "Tool - Application Wallpaper"),
        ] {
            let path = files.file(name, b"x");
            drop_files(window, std::slice::from_ref(&path), over_the_library());
            let form = create_form(window).unwrap_or_else(|| panic!("Create Theme opens for {name}"));
            assert_eq!(
                form.read_with(window, |form, _| form.step()),
                crate::dialogs::create::CreateStep::Form(kind)
            );
            let values = window.update(|_, cx| form.read(cx).values(cx));
            assert_eq!(values.source, path.to_string_lossy());
            assert_eq!(values.description, description);
            window.update(|window, cx| window.close_dialog(cx));
            draw(window);
        }
    }

    /// Two archives are sent to the service in the order dropped and the Theme Import dialog opens.
    #[gpui_kit::test]
    fn drop_of_two_archives_sends_import_themes_in_order(cx: &mut TestAppContext) {
        let files = DropFiles::new("zips");
        let (first, second) = (files.file("b.zip", b"zip"), files.file("a.ZIP", b"zip"));
        let (_app, window, _events, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        draw(window);
        let _ = requests.try_iter().count();

        drop_files(window, &[first.clone(), second.clone()], over_the_library());
        assert_eq!(
            import_requests(&requests),
            vec![vec![
                first.to_string_lossy().into_owned(),
                second.to_string_lossy().into_owned()
            ]],
            "one request with both files in the order dropped"
        );
        assert!(
            window.debug_bounds("import-summary").is_some(),
            "the Theme Import dialog is open"
        );
        assert!(create_form(window).is_none());

        // A drop on the dialog while the import runs joins it: the service queues the file behind the first. (The library page
        // under the modal dialog takes no drop, and its overlay does not show.)
        let third = files.file("c.zip", b"zip");
        let on_dialog = bounds_of("import-summary", window).center();
        drag_enters(window, std::slice::from_ref(&third), on_dialog);
        assert!(
            window.debug_bounds("drop-overlay").is_none(),
            "no overlay over a dialog"
        );
        drag_leaves(window);
        drop_files(window, std::slice::from_ref(&third), over_the_library());
        assert!(
            import_requests(&requests).is_empty(),
            "the page under the dialog takes no drop"
        );
        drop_files(window, std::slice::from_ref(&third), on_dialog);
        assert_eq!(
            import_requests(&requests),
            vec![vec![third.to_string_lossy().into_owned()]],
            "a drop while an import runs is sent as its own request"
        );
    }

    /// A `.url` file opens Create Theme with its address, as YouTube when the legacy check says so; one without a usable address
    /// is imported like any other file.
    #[gpui_kit::test]
    fn drop_of_a_url_file_opens_create_with_its_youtube_address_as_youtube(cx: &mut TestAppContext) {
        let files = DropFiles::new("url");
        let youtube = "https://www.youtube.com/watch?v=aaaaaaaaaaa";
        let (_app, window, _events, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        draw(window);
        let _ = requests.try_iter().count();

        let shortcut = files.file(
            "Video.url",
            format!("[InternetShortcut]\r\nURL={youtube}\r\n").as_bytes(),
        );
        drop_files(window, &[shortcut], over_the_library());
        let form = create_form(window).expect("Create Theme is open");
        assert_eq!(
            form.read_with(window, |form, _| form.step()),
            crate::dialogs::create::CreateStep::Form(WallpaperType::YouTube)
        );
        assert_eq!(window.update(|_, cx| form.read(cx).values(cx)).source, youtube);
        window.update(|window, cx| window.close_dialog(cx));
        draw(window);

        let page = files.file("Page.URL", b"[InternetShortcut]\nurl=https://example.com/page\n");
        drop_files(window, &[page], over_the_library());
        let form = create_form(window).expect("Create Theme is open");
        assert_eq!(
            form.read_with(window, |form, _| form.step()),
            crate::dialogs::create::CreateStep::Form(WallpaperType::Url)
        );
        assert_eq!(
            window.update(|_, cx| form.read(cx).values(cx)).source,
            "https://example.com/page"
        );
        window.update(|window, cx| window.close_dialog(cx));
        draw(window);

        // Only http and https are taken: a file address goes to the import with the file.
        let local = files.file(
            "Local.url",
            b"[InternetShortcut]\r\nURL=file:///C:/Windows/notepad.exe\r\n",
        );
        drop_files(window, std::slice::from_ref(&local), over_the_library());
        assert!(
            window.debug_bounds("create-heading").is_none(),
            "no Create Theme for a local address"
        );
        assert_eq!(
            import_requests(&requests),
            vec![vec![local.to_string_lossy().into_owned()]],
            "the file goes to the import"
        );
    }

    /// An address dragged from a browser (the one entry of `ExternalPaths` the patched gpui-pre-windows delivers) opens Create Theme at
    /// step 2: YouTube when the legacy check says so, else Url. It is never sent to the import.
    #[gpui_kit::test]
    fn drop_address_opens_create_with_a_url_or_youtube_address(cx: &mut TestAppContext) {
        let (_app, window, _events, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        draw(window);
        let _ = requests.try_iter().count();

        for (address, kind) in [
            ("https://www.youtube.com/watch?v=aaaaaaaaaaa", WallpaperType::YouTube),
            ("https://example.com/page?a=1", WallpaperType::Url),
            ("HTTP://Example.com/a.url", WallpaperType::Url),
        ] {
            drop_files(window, &[PathBuf::from(address)], over_the_library());
            let form = create_form(window).expect("Create Theme is open");
            assert_eq!(
                form.read_with(window, |form, _| form.step()),
                crate::dialogs::create::CreateStep::Form(kind),
                "{address}"
            );
            assert_eq!(window.update(|_, cx| form.read(cx).values(cx)).source, address);
            window.update(|window, cx| window.close_dialog(cx));
            draw(window);
        }
        assert!(import_requests(&requests).is_empty(), "an address is never imported");
    }

    /// The event sequence the patched `DragEnter` and `Drop` produce: Entered with one address entry (the drag is active, the layer
    /// shows, nothing opens), then Submit (Create Theme opens).
    #[gpui_kit::test]
    fn drop_address_entered_then_submit_opens_create(cx: &mut TestAppContext) {
        let (_app, window, _events, _requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        draw(window);
        let address = "https://example.com/video";
        drag_enters(window, &[PathBuf::from(address)], over_the_library());
        assert!(
            window.debug_bounds("drop-overlay").is_some(),
            "the layer shows while the drag is over"
        );
        assert!(create_form(window).is_none(), "nothing opens before the drop");

        window.simulate_event(gpui_kit::FileDropEvent::Submit {
            position: over_the_library(),
        });
        window.simulate_event(gpui_kit::FileDropEvent::Exited);
        window.simulate_event(gpui_kit::FileDropEvent::Ended);
        draw(window);
        let form = create_form(window).expect("Create Theme is open");
        assert_eq!(
            form.read_with(window, |form, _| form.step()),
            crate::dialogs::create::CreateStep::Form(WallpaperType::Url)
        );
        assert_eq!(window.update(|_, cx| form.read(cx).values(cx)).source, address);
    }

    /// An address among files or other addresses, or one the legacy check refuses, opens nothing and is not imported; neither does an
    /// address while the service is not connected or a modal dialog is open (as a file drop).
    #[gpui_kit::test]
    fn drop_address_over_a_dialog_or_disconnected_or_among_files_does_nothing(cx: &mut TestAppContext) {
        let files = DropFiles::new("address");
        let gif = files.file("a.gif", b"gif");
        let (_app, window, _events, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        draw(window);
        let _ = requests.try_iter().count();
        for entries in [
            vec![PathBuf::from("https://example.com/a"), gif.clone()],
            vec![
                PathBuf::from("https://example.com/a"),
                PathBuf::from("https://example.com/b"),
            ],
            vec![PathBuf::from("http://localhost/a")],
        ] {
            drop_files(window, &entries, over_the_library());
            assert!(create_form(window).is_none(), "{entries:?}");
            assert!(import_requests(&requests).is_empty(), "{entries:?}");
        }

        // A modal dialog hides the page: a drop of an address while Theme Import is open does not open Create Theme.
        let zip = files.file("a.zip", b"zip");
        drop_files(window, std::slice::from_ref(&zip), over_the_library());
        let _ = import_requests(&requests);
        assert!(
            window.debug_bounds("import-summary").is_some(),
            "the Theme Import dialog is open"
        );
        drop_files(window, &[PathBuf::from("https://example.com/a")], over_the_library());
        assert!(create_form(window).is_none(), "no Create Theme over a dialog");
        assert!(import_requests(&requests).is_empty());
    }

    /// While the service is not connected an address drop does nothing.
    #[gpui_kit::test]
    fn drop_address_while_disconnected_does_nothing(cx: &mut TestAppContext) {
        let (_app, window, _events, requests) = portal_started_with(vec![welcome("", Vec::new())], cx);
        draw(window);
        let _ = requests.try_iter().count();
        drop_files(window, &[PathBuf::from("https://example.com/a")], over_the_library());
        assert!(create_form(window).is_none(), "no Create Theme dialog opened");
        assert!(import_requests(&requests).is_empty());
    }

    /// The overlay's texts are centred in the outline in every direction, and the layout direction is the language's.
    #[gpui_kit::test]
    fn rtl_drop_overlay_centres_its_text_and_reads_right_to_left(cx: &mut TestAppContext) {
        let files = DropFiles::new("rtl");
        let gif = files.file("a.gif", b"gif");
        for (code, rtl) in [("EN", false), ("AR", true), ("HE", true)] {
            let (_app, window, sender) = portal_before_the_welcome(code, cx);
            assert_eq!(theme::direction().is_rtl(), rtl, "{code}");
            sender.try_send(LinkEvent::Connected).expect("the link event is taken");
            draw(window);
            sender
                .try_send(welcome("", Vec::new()))
                .expect("the link event is taken");
            draw(window);
            drag_enters(window, std::slice::from_ref(&gif), over_the_library());
            let outline = bounds_of("drop-outline", window);
            for part in ["drop-title", "drop-body"] {
                let text = bounds_of(part, window);
                assert!(
                    (f32::from(text.center().x - outline.center().x)).abs() < 1.0,
                    "{code}: {part} is centred in the outline: {text:?} in {outline:?}"
                );
                assert!(
                    outline.left() <= text.left() && text.right() <= outline.right(),
                    "{code}: {part} stays inside the outline: {text:?} in {outline:?}"
                );
            }
            drag_leaves(window);
        }
    }

    /// The Welcome of a service that has no answer to the data question yet (D-42).
    fn welcome_unanswered() -> LinkEvent {
        let LinkEvent::Event(PortalEvent::Welcome { mut settings, runtime }) = welcome("", Vec::new()) else {
            unreachable!("welcome builds a Welcome");
        };
        settings.consent_answered = false;
        LinkEvent::Event(PortalEvent::Welcome { settings, runtime })
    }

    /// The window has ended the entrance of its dialog and is drawn where it stays, so its parts can be pressed.
    fn settle_dialog(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        window.run_until_parked();
    }

    /// Whether the consent window is open: the dialog layer shows one and the Portal knows it.
    fn consent_open(window: &mut VisualTestContext) -> bool {
        settle_dialog(window);
        window.update(|window, cx| window.has_active_dialog(cx) && consent::is_open(cx))
    }

    /// Presses the element marked `name` in its middle; a press in the GPUI test window never reaches the OS.
    fn press(window: &mut VisualTestContext, name: &'static str) {
        let at = bounds_of(name, window).center();
        window.simulate_click(at, Modifiers::none());
        window.run_until_parked();
        draw(window);
    }

    /// The answers to the data question the Portal sent.
    fn consents(requests: &crossbeam_channel::Receiver<PortalRequest>) -> Vec<(bool, bool)> {
        requests
            .try_iter()
            .filter_map(|request| match request {
                PortalRequest::Change(SettingChange::DataConsent { telemetry, exception }) => {
                    Some((telemetry, exception))
                }
                _ => None,
            })
            .collect()
    }

    #[gpui_kit::test]
    fn consent_window_opens_when_the_answer_is_missing(cx: &mut TestAppContext) {
        let (_app, window, _events, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome_unanswered()], cx);

        assert!(consent_open(window), "the Welcome without an answer opens the window");
        let report = bounds_of("consent-report", window);
        let statistics = bounds_of("consent-statistics", window);
        let (later, save) = (bounds_of("consent-later", window), bounds_of("consent-save", window));
        assert!(
            report.bottom() <= statistics.top() && statistics.bottom() <= later.top(),
            "the first switch first, then the second, then the footer: {report:?} {statistics:?} {later:?}"
        );
        assert!(
            later.right() <= save.left(),
            "Save My Choice is the last: {later:?} {save:?}"
        );
        assert!(consents(&requests).is_empty(), "opening the window sends nothing");
        // Both switches start off: Save with nothing touched sends both off (see the save test); the window opened over
        // the Library with nothing stored.
        assert_eq!(consent::ConsentForm::default().values(), (false, false));
    }

    #[gpui_kit::test]
    fn consent_save_sends_both_switches_as_shown_off_by_default(cx: &mut TestAppContext) {
        let (_app, window, sender, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome_unanswered()], cx);
        assert!(consent_open(window));

        // Nothing touched: Save My Choice sends both off, once, and closes the window.
        press(window, "consent-save");
        assert_eq!(consents(&requests), [(false, false)]);
        assert!(!consent_open(window), "Save My Choice closes the window");

        // The answer has not been broadcast: the next Welcome asks again. Share Usage Statistics on, Save: telemetry true.
        sender.try_send(welcome_unanswered()).expect("the link event is taken");
        assert!(consent_open(window));
        press(window, "consent-statistics");
        press(window, "consent-save");
        assert_eq!(consents(&requests), [(true, false)], "the switches as shown");

        // Automatic Error Reporting on as well.
        sender.try_send(welcome_unanswered()).expect("the link event is taken");
        assert!(consent_open(window));
        press(window, "consent-report");
        press(window, "consent-statistics");
        press(window, "consent-save");
        assert_eq!(consents(&requests), [(true, true)]);
    }

    /// The Escape that closes a dialog over a settings page only closes the dialog: the observer of the key runs after the
    /// dialog's own Cancel, so the settings must not read the dialog as already gone.
    #[gpui_kit::test]
    fn escape_that_closes_a_dialog_over_the_settings_keeps_the_settings(cx: &mut TestAppContext) {
        use crate::settings::{Mode, SettingsTab};

        let (app, window, _events, _requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome_unanswered()], cx);
        assert!(consent_open(window));
        app.update_in(window, |app, window, cx| {
            app.set_mode(Mode::Settings(SettingsTab::General), window, cx);
        });
        assert!(consent_open(window), "the dialog stays open over the settings");

        window.simulate_keystrokes("escape");
        window.run_until_parked();
        assert!(!consent_open(window), "Escape closes the dialog");
        assert_eq!(
            app.read_with(window, |app, _| app.mode),
            Mode::Settings(SettingsTab::General),
            "the Escape that closed the dialog does not leave the settings"
        );

        window.update(|window, cx| window.blur(cx));
        window.simulate_keystrokes("escape");
        window.run_until_parked();
        assert_eq!(
            app.read_with(window, |app, _| app.mode),
            Mode::Library,
            "the next Escape, with no dialog, returns to the Library"
        );
    }

    #[gpui_kit::test]
    fn consent_ask_me_later_sends_nothing_and_the_window_returns_at_the_next_start(cx: &mut TestAppContext) {
        let (app, window, sender, requests) = portal_started_with(vec![LinkEvent::Connected, welcome_unanswered()], cx);

        // Ask Me Later, even with a switch turned on, sends nothing.
        assert!(consent_open(window));
        press(window, "consent-statistics");
        press(window, "consent-later");
        assert!(!consent_open(window));
        assert!(consents(&requests).is_empty(), "Ask Me Later sends nothing");

        // Escape sends nothing either.
        sender.try_send(welcome_unanswered()).expect("the link event is taken");
        assert!(consent_open(window), "the window returns while the answer is missing");
        window.simulate_keystrokes("escape");
        window.run_until_parked();
        assert!(!consent_open(window), "Escape closes the window");
        assert!(consents(&requests).is_empty(), "Escape sends nothing");

        // A click beside the window is no answer.
        sender.try_send(welcome_unanswered()).expect("the link event is taken");
        assert!(consent_open(window));
        let surface = window.debug_bounds("dialog-0").expect("the dialog is drawn");
        window.simulate_click(
            gpui_kit::point(surface.left() / 2., surface.center().y),
            Modifiers::none(),
        );
        window.run_until_parked();
        assert!(!consent_open(window), "a click outside closes the window");
        assert!(consents(&requests).is_empty(), "a click outside sends nothing");

        // The next start asks again, and a Welcome while the window is open does not open a second one.
        sender.try_send(welcome_unanswered()).expect("the link event is taken");
        assert!(consent_open(window));
        sender.try_send(welcome_unanswered()).expect("the link event is taken");
        settle_dialog(window);
        assert!(window.debug_bounds("dialog-1").is_none(), "one window at a time");

        // The service broadcast an answer meanwhile: the open window goes and a later Welcome does not bring it back.
        app.update_in(window, |app, window, cx| {
            app.on_link_event(
                LinkEvent::Event(PortalEvent::Changed(SettingChange::DataConsent {
                    telemetry: false,
                    exception: false,
                })),
                window,
                cx,
            );
        });
        assert!(!consent_open(window), "the broadcast answer closes the window");
        sender
            .try_send(welcome("", Vec::new()))
            .expect("the link event is taken");
        assert!(!consent_open(window));
        assert!(consents(&requests).is_empty());
    }

    #[gpui_kit::test]
    fn consent_window_is_not_shown_once_answered_or_editor_only(cx: &mut TestAppContext) {
        let unanswered = PortalSettings::default();
        let answered = PortalSettings {
            consent_answered: true,
            ..PortalSettings::default()
        };
        assert!(consent::should_ask(&unanswered, false));
        assert!(!consent::should_ask(&answered, false), "answered");
        assert!(
            !consent::should_ask(&unanswered, true),
            "a Portal that is not shown does not ask"
        );

        // An answered Welcome opens nothing.
        let (_app, window, _events, _requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        assert!(!consent_open(window));

        // A Portal started hidden for the tray's Customize does not ask; it asks when the window is shown.
        let (app, window, _events, requests) =
            portal_started(vec![LinkEvent::Connected, welcome_unanswered()], true, cx);
        assert!(!consent_open(window), "the hidden window does not ask");
        app.update_in(window, |app, window, cx| app.show_main_window("test", window, cx));
        assert!(consent_open(window), "the window the user sees asks");
        assert!(consents(&requests).is_empty());
    }

    /// The view the service sends after a restore or a reset (`PortalEvent::Settings`): the Welcome's settings with `edit` applied.
    fn settings_event(answered: bool, edit: impl FnOnce(&mut PortalSettings)) -> LinkEvent {
        let LinkEvent::Event(PortalEvent::Welcome { mut settings, .. }) = welcome("", Vec::new()) else {
            unreachable!("welcome builds a Welcome");
        };
        settings.consent_answered = answered;
        edit(&mut settings);
        LinkEvent::Event(PortalEvent::Settings(settings))
    }

    #[gpui_kit::test]
    fn system_a_settings_event_reloads_every_page_and_asks_for_consent_again_when_unanswered(cx: &mut TestAppContext) {
        let (app, window, sender, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        assert!(!consent_open(window), "the answered Welcome asks nothing");
        let mode_before = app.read_with(window, |app, _| app.theme_mode());
        assert_ne!(mode_before, sucrose_core::settings::ThemeMode::Dark);

        // A restored view that carries an answer reloads the pages (the theme mode of the new view is applied at once) and asks
        // nothing.
        sender
            .try_send(settings_event(true, |settings| {
                settings.theme_mode = sucrose_core::settings::ThemeMode::Dark
            }))
            .expect("the link event is taken");
        window.run_until_parked();
        draw(window);
        assert_eq!(
            app.read_with(window, |app, _| app.theme_mode()),
            sucrose_core::settings::ThemeMode::Dark
        );
        assert!(app.read_with(window, |app, _| {
            app.settings.as_ref().is_some_and(|s| s.consent_answered)
        }));
        assert!(!consent_open(window), "an answered view opens nothing");

        // A reset or a classic restore leaves no answer: the data question opens again over the page (D-42), nothing is sent.
        sender
            .try_send(settings_event(false, |settings| {
                settings.theme_mode = sucrose_core::settings::ThemeMode::Light
            }))
            .expect("the link event is taken");
        assert!(consent_open(window), "the view without an answer opens the window");
        assert_eq!(
            app.read_with(window, |app, _| app.theme_mode()),
            sucrose_core::settings::ThemeMode::Light
        );
        assert!(consents(&requests).is_empty(), "opening the window sends nothing");

        // Another view without an answer does not open a second window.
        sender
            .try_send(settings_event(false, |_| {}))
            .expect("the link event is taken");
        settle_dialog(window);
        assert!(window.debug_bounds("dialog-1").is_none(), "one window at a time");

        // A view that carries an answer (a backup that has one) closes the window that is open.
        sender
            .try_send(settings_event(true, |_| {}))
            .expect("the link event is taken");
        assert!(!consent_open(window), "the answer in the new view closes the window");
        assert!(consents(&requests).is_empty());
    }

    #[gpui_kit::test]
    fn a_rejected_data_consent_says_so_once_and_keeps_the_broadcast_answer(cx: &mut TestAppContext) {
        let (app, window, _events, requests) =
            portal_started_with(vec![LinkEvent::Connected, welcome("", Vec::new())], cx);
        draw(window);
        let before = toasts(window);
        app.update_in(window, |app, window, cx| {
            app.on_link_event(
                LinkEvent::Event(PortalEvent::Rejected {
                    reason: "refused".to_owned(),
                    change: SettingChange::DataConsent {
                        telemetry: true,
                        exception: true,
                    },
                }),
                window,
                cx,
            );
        });
        draw(window);
        assert_eq!(toasts(window), before + 1, "one save-failed toast");
        let kept = app.read_with(window, |app, _| {
            app.settings.as_ref().map(|s| (s.telemetry_data, s.exception_data))
        });
        assert_eq!(kept, Some((false, false)), "the broadcast values stay");
        assert!(consents(&requests).is_empty());
    }
}
