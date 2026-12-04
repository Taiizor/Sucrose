//! The Other page (UI-SPEC "Other"): the Priority group with the read-only Internet Agent and the Developer group in this
//! phase. The Developer group's Open DevTools button asks the service to open the developer tools of a running web
//! wallpaper; nothing else ever opens them (D-13). The page shows only what the service reported: the monitors that play
//! a wallpaper on a web engine come from the runtime state, the agent from the settings.

use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::Button,
    input::{Input, InputEvent, InputState},
    switch::Switch,
    tooltip::Tooltip,
};
use gpui_kit::*;
use sucrose_core::settings::EngineType;
use sucrose_ipc::portal::{PortalRequest, PortalSettings, RuntimeState, SettingChange};

use super::{
    row::{
        Choice, ChoiceSelect, ControlState, NUMBER_WIDTH, PortField, SettingRow, choice_select, control_state,
        footer_line, label_text, on_choice, select_box, show_choice,
    },
    wallpaper::info_alert,
};
use crate::{
    dialogs::restart::{RestartSetting, affected_engines, open_restart_prompt, should_prompt},
    i18n::tr,
    ipc::ServiceLink,
};

/// What the Open DevTools button can do for the wallpapers that run now (UI-SPEC E10: empty and partial).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DevToolsState {
    /// No wallpaper plays on a web engine: the button is disabled with its tooltip.
    Disabled,
    /// One monitor plays one: the button targets it directly.
    Single(String),
    /// Several monitors play one: the Screen select picks the target.
    Choose(Vec<String>),
}

/// The state of the button for `running`, the monitor and the engine of each wallpaper the service reports. A monitor is
/// listed once, in the service's order. The developer-mode switch does not matter (D-13).
pub fn open_devtools_state(running: &[(String, EngineType)]) -> DevToolsState {
    let mut monitors: Vec<String> = Vec::new();
    for (monitor, engine) in running {
        if matches!(engine, EngineType::WebViewLive | EngineType::CefSharpLive) && !monitors.contains(monitor) {
            monitors.push(monitor.clone());
        }
    }
    match monitors.len() {
        0 => DevToolsState::Disabled,
        1 => DevToolsState::Single(monitors.remove(0)),
        _ => DevToolsState::Choose(monitors),
    }
}

/// The most characters the Internet Agent field shows (the maximum length of the legacy field, UI-SPEC E2).
pub const AGENT_MAX_CHARS: usize = 100;

/// What the Internet Agent field shows for `value`, the `User-Agent` of Sucrose's own HTTP requests: a value of at most
/// [`AGENT_MAX_CHARS`] characters as it is, a longer one cut to its first `AGENT_MAX_CHARS - 1` characters and an ellipsis
/// (counted by characters, never by bytes). It is a display rule only: what Sucrose sends does not change.
pub fn internet_agent_display(value: &str) -> String {
    if value.chars().count() <= AGENT_MAX_CHARS {
        return value.to_owned();
    }
    value
        .chars()
        .take(AGENT_MAX_CHARS - 1)
        .chain(std::iter::once('…'))
        .collect()
}

/// The text of a monitor in the Screen select: its device name without the Windows namespace prefix.
pub fn screen_label(monitor: &str) -> SharedString {
    SharedString::from(monitor.trim_start_matches(r"\\.\").to_owned())
}

/// The Other settings page.
pub struct OtherPage {
    link: ServiceLink,
    settings: Option<PortalSettings>,
    connected: bool,
    /// The monitor and the engine of each wallpaper that runs now, as the service last reported.
    running: Vec<(String, EngineType)>,
    /// The Screen select, shown when several monitors play a web wallpaper.
    screens: ChoiceSelect<String>,
    /// The monitor the Screen select chose.
    chosen: Option<String>,
    /// The Debugging Port field.
    port: PortField,
    /// The read-only Internet Agent field.
    agent: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

/// The restart prompt a committed developer setting raises, with the committed value and the stored one as text for
/// the comparison; `None` for every other change. Both web engines read these settings when a wallpaper starts.
pub fn restart_trigger(
    change: &SettingChange,
    previous: &PortalSettings,
    now: &PortalSettings,
) -> Option<(RestartSetting, String, String)> {
    match change {
        SettingChange::DeveloperMode(_) => Some((
            RestartSetting::DeveloperMode,
            now.developer_mode.to_string(),
            previous.developer_mode.to_string(),
        )),
        SettingChange::DeveloperPort(_) => Some((
            RestartSetting::DeveloperPort,
            now.developer_port.to_string(),
            previous.developer_port.to_string(),
        )),
        _ => None,
    }
}

/// The legacy hint with the debugging port in its address.
pub fn hint_text(port: u16) -> SharedString {
    SharedString::from(tr("Portal.OtherSettingPage.Developer.DeveloperHint").replace("{0}", &port.to_string()))
}

impl OtherPage {
    /// A page that shows skeletons until the service reports the settings.
    pub fn new(link: ServiceLink, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let screens = choice_select(Vec::new(), None, window, cx);
        let subscription = on_choice(&screens, window, cx, |this, monitor, _, cx| {
            this.chosen = Some(monitor);
            cx.notify();
        });
        let port = PortField::new(window, cx);
        let agent = cx.new(|cx| InputState::new(window, cx));
        // Enter and leaving the field commit what was typed (UI-SPEC: not per keystroke).
        let port_commit = cx.subscribe_in(&port.state, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit_port(window, cx);
            }
        });
        Self {
            link,
            settings: None,
            connected: false,
            running: Vec::new(),
            screens,
            chosen: None,
            port,
            agent,
            _subscriptions: vec![subscription, port_commit],
        }
    }

    /// Whether the service is connected.
    pub fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
        if self.connected != connected {
            self.connected = connected;
            cx.notify();
        }
    }

    /// The service reported every setting (Welcome): the port field shows the stored port and the agent field the
    /// `User-Agent` of Sucrose's own HTTP requests.
    pub fn load(&mut self, settings: &PortalSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.settings = Some(settings.clone());
        self.port.show(settings.developer_port, window, cx);
        let shown = SharedString::from(internet_agent_display(&settings.user_agent));
        self.agent.update(cx, |state, cx| state.set_value(shown, window, cx));
        cx.notify();
    }

    /// A setting changed or its change was refused. The switch is drawn from the settings and the port field shows the
    /// broadcast port again; a committed change is saved before the restart prompt opens, whatever the answer, and a
    /// refused one leaves the settings as they were, so it never prompts (UI-SPEC E12).
    pub fn on_setting(
        &mut self,
        settings: &PortalSettings,
        change: &SettingChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let previous = self.settings.replace(settings.clone());
        if let Some(previous) = previous
            && let Some((setting, committed, stored)) = restart_trigger(change, &previous, settings)
        {
            let running: Vec<EngineType> = self.running.iter().map(|(_, engine)| *engine).collect();
            if should_prompt(setting, &committed, &stored, &running) {
                let engines = affected_engines(setting, &running);
                open_restart_prompt(setting, engines, self.link.clone(), window, cx);
            }
        }
        if matches!(change, SettingChange::DeveloperPort(_)) {
            self.port.show(settings.developer_port, window, cx);
        }
        cx.notify();
    }

    /// Commits the port field: the clamped value is shown and sent when it differs from the stored one; an empty
    /// field reverts.
    fn commit_port(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else { return };
        let previous = settings.developer_port;
        if self.state() != ControlState::Enabled {
            self.port.show(previous, window, cx);
            return;
        }
        if let Some(port) = self.port.commit(previous, window, cx) {
            self.link
                .send(PortalRequest::Change(SettingChange::DeveloperPort(port)));
        }
    }

    /// The Debugging Port field, for the live switch test.
    #[cfg(test)]
    pub fn port_state(&self) -> &Entity<gpui_kit::component::input::InputState> {
        &self.port.state
    }

    /// The language changed. The page keeps no translated text of its own (the monitor names are the OS's), so it only
    /// draws again.
    pub fn rebuild_labels(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    /// The service reported what runs (Welcome and Runtime): the Screen select lists the monitors of the web wallpapers.
    pub fn set_runtime(&mut self, runtime: &RuntimeState, window: &mut Window, cx: &mut Context<Self>) {
        self.running.clone_from(&runtime.running_engines);
        if let DevToolsState::Choose(monitors) = open_devtools_state(&self.running) {
            if !self.chosen.as_ref().is_some_and(|chosen| monitors.contains(chosen)) {
                self.chosen = monitors.first().cloned();
            }
            let items = monitors
                .iter()
                .map(|monitor| Choice::new(monitor.clone(), screen_label(monitor)))
                .collect();
            self.screens.update(cx, |state, cx| state.set_items(items, window, cx));
            if let Some(chosen) = &self.chosen {
                show_choice(&self.screens, chosen, window, cx);
            }
        }
        cx.notify();
    }

    /// Whether the keyboard is in a select or a field of this page (Escape then belongs to it): the Screen select, the
    /// Debugging Port field or the read-only Internet Agent field.
    pub fn field_focused(&self, window: &Window, cx: &App) -> bool {
        self.screens.read(cx).focus_handle(cx).contains_focused(window, cx)
            || self.port.focused(window, cx)
            || self.agent.read(cx).focus_handle(cx).contains_focused(window, cx)
    }

    /// The Internet Agent field, for the tests of the window's keys.
    #[cfg(test)]
    pub fn agent_field(&self) -> Entity<InputState> {
        self.agent.clone()
    }

    fn state(&self) -> ControlState {
        control_state(self.settings.is_some(), self.connected)
    }

    /// The monitor Open DevTools goes to now, if there is one.
    fn target(&self) -> Option<String> {
        match open_devtools_state(&self.running) {
            DevToolsState::Disabled => None,
            DevToolsState::Single(monitor) => Some(monitor),
            DevToolsState::Choose(monitors) => self
                .chosen
                .clone()
                .filter(|chosen| monitors.contains(chosen))
                .or_else(|| monitors.first().cloned()),
        }
    }

    /// Asks the service to open the developer tools of the chosen wallpaper (D-13); the answer is a toast on failure.
    fn open_devtools(&self) {
        if self.state() != ControlState::Enabled {
            return;
        }
        if let Some(monitor) = self.target() {
            self.link.send(PortalRequest::OpenDevTools { monitor });
        }
    }

    /// The footer of the Developer Tools row: the Screen select when several wallpapers run, then Open DevTools.
    fn open_devtools_lines(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = self.state();
        let devtools = open_devtools_state(&self.running);
        let enabled = !state.disabled() && devtools != DevToolsState::Disabled;
        let mut lines = Vec::new();
        if matches!(devtools, DevToolsState::Choose(_)) {
            lines.push(footer_line(
                tr("Portal.OtherSettingPage.Developer.OpenDevTools.Screen"),
                select_box(&self.screens, state.disabled()),
            ));
        }
        let button = Button::new("open-devtools")
            .outline()
            .label(tr("Portal.OtherSettingPage.Developer.OpenDevTools"))
            .disabled(!enabled)
            .on_click(cx.listener(|this, _: &ClickEvent, _, _| this.open_devtools()));
        // The reason the button is off is its tooltip: only when no web wallpaper runs.
        let boxed = if devtools == DevToolsState::Disabled {
            let reason = tr("Portal.OtherSettingPage.Developer.OpenDevTools.Disabled");
            div()
                .id("open-devtools-box")
                .tooltip(move |window, cx| Tooltip::new(reason.clone()).build(window, cx))
                .child(button)
                .into_any_element()
        } else {
            div().child(button).into_any_element()
        };
        lines.push(
            crate::theme::row()
                .w_full()
                .justify_flex_end()
                .child(boxed)
                .into_any_element(),
        );
        lines
    }

    /// The Priority group: the Internet Agent row (legacy: a read-only text box with a maximum length of 100). The field
    /// can be focused, selected and copied but never changes the text; a value cut for the display shows the whole agent as
    /// the tooltip, and no request is ever sent from it (the service decides what is sent, 05-05).
    fn priority_group(&self, cx: &mut Context<Self>) -> AnyElement {
        let full = self
            .settings
            .as_ref()
            .map(|settings| SharedString::from(settings.user_agent.clone()))
            .filter(|agent| agent.chars().count() > AGENT_MAX_CHARS);
        let field = div()
            .id("internet-agent-box")
            .w_full()
            .child(Input::new(&self.agent).readonly(true));
        let field = match full {
            Some(full) => field
                .tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
                .into_any_element(),
            None => field.into_any_element(),
        };
        let row = SettingRow::new(
            tr("Portal.OtherSettingPage.Agent"),
            Some(tr("Portal.OtherSettingPage.Agent.Description")),
        )
        .footer(field)
        .state(self.state())
        .build(cx);
        super::group(tr("Portal.Area.Priority"), vec![row])
    }

    /// The Default Developer Tools switch.
    fn developer_mode_switch(&self, cx: &mut Context<Self>) -> Switch {
        let on = self.settings.as_ref().is_some_and(|settings| settings.developer_mode);
        Switch::new("developer-mode")
            .checked(on)
            .disabled(self.state().disabled())
            .accessibility_label(label_text("Portal.OtherSettingPage.Developer.DeveloperMode"))
            .on_click(cx.listener(|this, value: &bool, _, _| {
                if this.state() == ControlState::Enabled {
                    this.link
                        .send(PortalRequest::Change(SettingChange::DeveloperMode(*value)));
                }
            }))
    }

    /// The Developer group: the Developer Tools row with the developer-mode switch, the debugging port, the legacy hint,
    /// the note that DevTools never open by themselves and the Open DevTools button.
    fn developer_group(&self, cx: &mut Context<Self>) -> AnyElement {
        let port = self.settings.as_ref().map_or(0, |settings| settings.developer_port);
        let mut row = SettingRow::new(
            tr("Portal.OtherSettingPage.Developer"),
            Some(tr("Portal.OtherSettingPage.Developer.Description")),
        )
        .footer(footer_line(
            label_text("Portal.OtherSettingPage.Developer.DeveloperMode"),
            self.developer_mode_switch(cx),
        ))
        .footer(footer_line(
            label_text("Portal.OtherSettingPage.Developer.DeveloperPort"),
            div()
                .w(px(NUMBER_WIDTH))
                .child(Input::new(&self.port.state).disabled(self.state().disabled())),
        ))
        .footer(info_alert(hint_text(port), cx))
        .footer(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(tr("Portal.OtherSettingPage.Developer.OpenDevTools.Note")),
        )
        .state(self.state());
        for line in self.open_devtools_lines(cx) {
            row = row.footer(line);
        }
        super::group(tr("Portal.Area.Developer"), vec![row.build(cx)])
    }
}

impl Render for OtherPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        super::column(
            "settings-other",
            vec![self.priority_group(cx), self.developer_group(cx)],
        )
    }
}

/// The legacy keys of the rows this page shows, in the order of its rows (`rows::SETTING_ROWS` is checked against it).
#[cfg(test)]
pub const KEYS: &[&str] = &[
    "Portal.OtherSettingPage.Agent",
    "Portal.OtherSettingPage.Developer",
    "Portal.OtherSettingPage.Developer.DeveloperMode",
    "Portal.OtherSettingPage.Developer.DeveloperPort",
];

#[cfg(test)]
mod tests {
    use sucrose_core::settings::EngineType::{CefSharpLive, MpvPlayerLive, WebViewLive};

    use gpui_kit::component::input::SelectAll;
    use gpui_kit::{Focusable as _, SharedString};
    use sucrose_core::language::{Language, Source};
    use sucrose_ipc::portal::{PortalSettings, SettingChange};

    use super::{
        AGENT_MAX_CHARS, DevToolsState, OtherPage, hint_text, internet_agent_display, label_text, open_devtools_state,
        restart_trigger, screen_label,
    };
    use crate::{
        dialogs::restart::RestartSetting,
        i18n::{self, test_log},
        ipc::ServiceLink,
    };

    fn running(
        list: &[(&str, sucrose_core::settings::EngineType)],
    ) -> Vec<(String, sucrose_core::settings::EngineType)> {
        list.iter()
            .map(|(monitor, engine)| ((*monitor).to_owned(), *engine))
            .collect()
    }

    #[test]
    fn other_open_devtools_is_disabled_when_no_web_engine_wallpaper_runs() {
        assert_eq!(open_devtools_state(&[]), DevToolsState::Disabled);
        assert_eq!(
            open_devtools_state(&running(&[("D1", MpvPlayerLive), ("D2", MpvPlayerLive)])),
            DevToolsState::Disabled
        );
    }

    #[test]
    fn other_open_devtools_targets_the_only_web_wallpaper_directly() {
        assert_eq!(
            open_devtools_state(&running(&[("D1", CefSharpLive)])),
            DevToolsState::Single("D1".to_owned())
        );
        // Another engine's wallpaper does not make a Screen select necessary.
        assert_eq!(
            open_devtools_state(&running(&[("D1", MpvPlayerLive), ("D2", WebViewLive)])),
            DevToolsState::Single("D2".to_owned())
        );
    }

    #[test]
    fn other_open_devtools_asks_for_the_screen_when_several_web_wallpapers_run() {
        assert_eq!(
            open_devtools_state(&running(&[
                ("D1", CefSharpLive),
                ("D3", CefSharpLive),
                ("D1", CefSharpLive)
            ])),
            DevToolsState::Choose(vec!["D1".to_owned(), "D3".to_owned()]),
            "a monitor is listed once, in the service's order"
        );
    }

    #[test]
    fn other_screen_label_drops_the_windows_device_prefix() {
        assert_eq!(&*screen_label(r"\\.\DISPLAY1"), "DISPLAY1");
        assert_eq!(&*screen_label("DP-1"), "DP-1");
    }

    fn settings() -> PortalSettings {
        PortalSettings {
            app_exit: false,
            background_opacity: 0,
            library_pagination: 1,
            library_move: false,
            hint_tray_icon: false,
            gif_engine: sucrose_core::settings::EngineType::default(),
            url_engine: sucrose_core::settings::EngineType::default(),
            web_engine: sucrose_core::settings::EngineType::default(),
            video_engine: sucrose_core::settings::EngineType::default(),
            youtube_engine: sucrose_core::settings::EngineType::default(),
            application_engine: sucrose_core::settings::EngineType::default(),
            ..PortalSettings::default()
        }
    }

    #[test]
    fn other_a_committed_developer_setting_names_its_restart_prompt() {
        let previous = settings();
        let mut now = settings();
        now.developer_mode = true;
        now.developer_port = 9222;

        assert_eq!(
            restart_trigger(&SettingChange::DeveloperMode(true), &previous, &now),
            Some((RestartSetting::DeveloperMode, "true".to_owned(), "false".to_owned()))
        );
        assert_eq!(
            restart_trigger(&SettingChange::DeveloperPort(9222), &previous, &now),
            Some((RestartSetting::DeveloperPort, "9222".to_owned(), "0".to_owned()))
        );
        assert_eq!(restart_trigger(&SettingChange::AppExit(true), &previous, &now), None);
    }

    #[test]
    fn other_the_legacy_hint_names_the_debugging_port() {
        let hint = hint_text(9222);

        assert!(hint.contains("http://localhost:9222"), "{hint}");
        assert!(!hint.contains("{0}"), "{hint}");
    }

    /// A sample agent in the pattern the server checks, padded with digits to exactly `chars` characters.
    fn sample_agent(chars: usize) -> String {
        const HEAD: &str = "Sucrose/";
        const TAIL: &str = " (Windows NT 10.0; Wallpaper Engine) SucroseWebKit";
        let digits = chars - HEAD.len() - TAIL.len();
        let agent = format!("{HEAD}{}{TAIL}", "7".repeat(digits));
        assert_eq!(agent.chars().count(), chars);
        agent
    }

    #[test]
    fn other_internet_agent_display_cuts_at_100_characters() {
        // A 150-character agent in the server's pattern: 99 characters and the ellipsis, 100 in all.
        let long = sample_agent(150);
        let shown = internet_agent_display(&long);
        assert_eq!(shown.chars().count(), AGENT_MAX_CHARS);
        assert!(shown.ends_with('…'), "{shown}");
        assert!(long.starts_with(&shown[..shown.len() - '…'.len_utf8()]));
        assert_eq!(
            shown.chars().take(99).collect::<String>(),
            long.chars().take(99).collect::<String>()
        );

        // Exactly 100 characters, 101 characters and the legacy default.
        let exact = sample_agent(100);
        assert_eq!(internet_agent_display(&exact), exact);
        assert_eq!(internet_agent_display(&sample_agent(101)).chars().count(), 100);
        let default = "Sucrose/2.4 (Windows NT 10.0; Wallpaper Engine) SucroseWebKit";
        assert_eq!(internet_agent_display(default), default);

        // Characters are counted, not bytes: 100 two-byte characters stay whole, 150 are cut to 99 and the ellipsis.
        let wide = "é".repeat(100);
        assert_eq!(internet_agent_display(&wide), wide);
        let cut = internet_agent_display(&"é".repeat(150));
        assert_eq!(cut.chars().count(), 100);
        assert_eq!(cut, format!("{}…", "é".repeat(99)));
    }

    /// The page on a recording link with `agent` loaded, drawn once, and the field of the Internet Agent focused.
    fn agent_page<'a>(
        cx: &'a mut gpui_kit::TestAppContext,
        agent: &str,
    ) -> (
        gpui_kit::Entity<OtherPage>,
        &'a mut gpui_kit::VisualTestContext,
        crossbeam_channel::Receiver<sucrose_ipc::portal::PortalRequest>,
    ) {
        cx.update(gpui_kit::init);
        let (link, queue) = ServiceLink::recording();
        let (page, window) = cx.add_window_view(move |window, cx| OtherPage::new(link, window, cx));
        let settings = PortalSettings {
            user_agent: agent.to_owned(),
            ..settings()
        };
        page.update_in(window, |page, window, cx| {
            page.set_connected(true, cx);
            page.load(&settings, window, cx);
        });
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        let field = page.read_with(window, |page, _| page.agent.clone());
        window.update(|window, cx| {
            let handle = field.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        });
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        (page, window, queue)
    }

    #[gpui_kit::test]
    fn other_internet_agent_is_selectable(cx: &mut gpui_kit::TestAppContext) {
        let agent = sample_agent(150);
        let (page, window, queue) = agent_page(cx, &agent);
        let field = page.read_with(window, |page, _| page.agent.clone());
        let shown = SharedString::from(internet_agent_display(&agent));
        assert_eq!(field.read_with(window, |state, _| state.value()), shown);

        // Select All selects the whole text the field shows, not the agent behind it.
        window.dispatch_action(SelectAll);
        window.run_until_parked();
        let (selected, length) = field.read_with(window, |state, _| (state.selected_range(), state.value().len()));
        assert_eq!(selected, 0..length);
        assert!(length > 0);
        assert!(queue.try_recv().is_err(), "selecting sends nothing");
    }

    #[gpui_kit::test]
    fn other_internet_agent_is_read_only(cx: &mut gpui_kit::TestAppContext) {
        let agent = "Sucrose/9.9.9 (Windows NT 10.0; Wallpaper Engine) SucroseWebKit";
        let (page, window, queue) = agent_page(cx, agent);
        let field = page.read_with(window, |page, _| page.agent.clone());
        assert_eq!(field.read_with(window, |state, _| state.value()).as_ref(), agent);

        // Typing, deleting and pasting in the test window (never OS input) change nothing and send nothing.
        window.simulate_keystrokes("x y z");
        window.simulate_keystrokes("backspace");
        window.simulate_keystrokes("delete");
        window.run_until_parked();

        assert_eq!(field.read_with(window, |state, _| state.value()).as_ref(), agent);
        assert!(queue.try_recv().is_err(), "the field sends no request");
    }

    #[gpui_kit::test]
    fn other_developer_footer_labels_lose_the_trailing_colon_of_the_legacy_text(cx: &mut gpui_kit::TestAppContext) {
        const LABELS: [(&str, &str); 2] = [
            (
                "Portal.OtherSettingPage.Developer.DeveloperMode",
                "Default Developer Tools",
            ),
            ("Portal.OtherSettingPage.Developer.DeveloperPort", "Debugging Port"),
        ];
        cx.update(gpui_kit::init);
        let (link, _queue) = ServiceLink::recording();
        let (page, window) = cx.add_window_view(move |window, cx| OtherPage::new(link, window, cx));
        page.update_in(window, |page, window, cx| {
            page.set_connected(true, cx);
            page.load(&settings(), window, cx);
        });
        for code in ["EN", "AR", "HE"] {
            window.update(|_, cx| {
                let language = Language::from_code(code).expect("one of the 25 languages");
                i18n::apply_language(language, Source::Settings, cx);
            });
            page.update(window, |page, cx| page.rebuild_labels(cx));
            test_log::start();
            window.run_until_parked();
            window.update(|window, cx| {
                _ = window.draw(cx);
            });
            let drawn = test_log::take();
            for (key, english) in LABELS {
                // What `label_text` gives: in Arabic and Hebrew one right-to-left run that ends before the colon.
                let label = label_text(key);
                assert!(!label.contains(':'), "{code}: {label:?}");
                if code == "EN" {
                    assert_eq!(label.as_ref(), english);
                }
                let texts: Vec<&str> = drawn
                    .iter()
                    .filter(|(drawn_key, _)| drawn_key == key)
                    .map(|(_, text)| text.as_str())
                    .collect();
                assert!(
                    !texts.is_empty() && texts.iter().all(|text| *text == label.as_ref()),
                    "{code}: every text the page builds from {key} is its label without the colon: {texts:?}"
                );
            }
        }
    }
}
