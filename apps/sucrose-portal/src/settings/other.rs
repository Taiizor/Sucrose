//! The Other page (UI-SPEC "Other"): the Priority group with the read-only Internet Agent and the Developer group in this
//! phase. The Developer group's Open DevTools button asks the service to open the developer tools of a running web
//! wallpaper; nothing else ever opens them (D-13). The page shows only what the service reported: the monitors that play
//! a wallpaper on a web engine come from the runtime state, the agent from the settings.

use std::rc::Rc;

use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::Button,
    input::{Input, InputEvent, InputState},
    switch::Switch,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::settings::{EngineType, UpdateAutoType, UpdateChannelType, UpdateExtensionType};
use sucrose_ipc::portal::{PortalRequest, PortalSettings, RuntimeState, STORAGE_UNITS, SettingChange};

use super::{
    row::{
        Choice, ChoiceSelect, ControlState, NUMBER_WIDTH, NumberField, PortField, SELECT_WIDTH, SettingRow,
        choice_select, commit_number, control_state, footer_line, label_text, on_choice, select_box, set_choices,
        show_choice,
    },
    wallpaper::info_alert,
};
use crate::{
    dialogs::{
        consent::open_new_id_question,
        restart::{RestartSetting, affected_engines, open_restart_prompt, should_prompt},
    },
    i18n::{tr, tr_with},
    ipc::ServiceLink,
    theme::{own_direction_tooltip, text_tooltip},
    toast,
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
    /// macOS, only WKWebView wallpapers run: Safari's Web Inspector inspects them, so the button is disabled with a tooltip
    /// that says so.
    InspectorOnly,
}

/// The state of the button for `running`, the monitor and the engine of each wallpaper the service reports, on the OS `os`
/// (a value of `std::env::consts::OS`). A monitor is listed once, in the service's order. The developer-mode switch does
/// not matter (D-13). On macOS only CEF wallpapers count: nothing can open the tools of a WKWebView one from outside, which
/// Safari's Web Inspector does (D-22).
pub fn open_devtools_state(running: &[(String, EngineType)], os: &str) -> DevToolsState {
    let mut monitors: Vec<String> = Vec::new();
    let mut inspector_only = false;
    for (monitor, engine) in running {
        match engine {
            EngineType::WebViewLive if os == "macos" => inspector_only = true,
            EngineType::WebViewLive | EngineType::CefSharpLive if !monitors.contains(monitor) => {
                monitors.push(monitor.clone());
            }
            _ => {}
        }
    }
    match monitors.len() {
        0 if inspector_only => DevToolsState::InspectorOnly,
        0 => DevToolsState::Disabled,
        1 => DevToolsState::Single(monitors.remove(0)),
        _ => DevToolsState::Choose(monitors),
    }
}

/// The engines of `running` a committed developer setting is asked about on the OS `os`. WKWebView has no debugging port
/// (the note under the field says the port applies to CEF), so on macOS a new port is asked about without it.
fn prompted_engines(running: &[(String, EngineType)], setting: RestartSetting, os: &str) -> Vec<EngineType> {
    running
        .iter()
        .map(|(_, engine)| *engine)
        .filter(|engine| {
            !(os == "macos" && setting == RestartSetting::DeveloperPort && *engine == EngineType::WebViewLive)
        })
        .collect()
}

/// The most characters the Internet Agent field shows (the maximum length of the legacy field, UI-SPEC E2).
pub const AGENT_MAX_CHARS: usize = 100;

/// The shortest and the longest Discord refresh interval in seconds (legacy `DiscordRefreshDelay`).
const DISCORD_DELAY: (u32, u32) = (60, 3600);

/// The range of the Download Bandwidth Limit (`Update.LimitValue`); 0 means no limit.
const UPDATE_LIMIT: (u32, u32) = (0, 99_999_999);

/// The units the Download Bandwidth Limit offers, smallest first (05-UI-SPEC "Other page"): the legacy page listed every unit and
/// enabled only Megabyte and the larger ones.
pub const LIMIT_UNITS: [&str; 3] = ["Kilobyte", "Megabyte", "Gigabyte"];

/// The options of the Update Channel select: Default is the release channel, Developer the pre-release one.
pub fn channel_choices() -> Vec<Choice<UpdateChannelType>> {
    [
        (UpdateChannelType::Release, "Portal.Enum.UpdateChannelType.Release"),
        (
            UpdateChannelType::PreRelease,
            "Portal.Enum.UpdateChannelType.PreRelease",
        ),
    ]
    .into_iter()
    .map(|(value, key)| Choice::new(value, tr(key)))
    .collect()
}

/// The options of the Update Method select, each with the extension of its package after the legacy name.
pub fn method_choices() -> Vec<Choice<UpdateExtensionType>> {
    [
        (
            UpdateExtensionType::Compressed,
            "Portal.Enum.UpdateExtensionType.Compressed",
            "Portal.OtherSettingPage.Update.Compressed",
        ),
        (
            UpdateExtensionType::Executable,
            "Portal.Enum.UpdateExtensionType.Executable",
            "Portal.OtherSettingPage.Update.Executable",
        ),
    ]
    .into_iter()
    .map(|(value, key, extension)| Choice::new(value, tr(key)).with_suffix(tr(extension)))
    .collect()
}

/// The options of the "How the Check Will be Performed" select, in the legacy order.
pub fn mode_choices() -> Vec<Choice<UpdateAutoType>> {
    [
        (UpdateAutoType::Visible, "Portal.Enum.UpdateAutoType.Visible"),
        (UpdateAutoType::SemiSilent, "Portal.Enum.UpdateAutoType.SemiSilent"),
        (UpdateAutoType::UpdateSilent, "Portal.Enum.UpdateAutoType.UpdateSilent"),
        (
            UpdateAutoType::CompleteSilent,
            "Portal.Enum.UpdateAutoType.CompleteSilent",
        ),
    ]
    .into_iter()
    .map(|(value, key)| Choice::new(value, tr(key)))
    .collect()
}

/// A storage unit with "per second": the legacy name of a unit is its text, one that is no legacy name stays as stored.
fn per_second(unit: &str) -> SharedString {
    let name = if STORAGE_UNITS.contains(&unit) {
        tr(&format!("Portal.Enum.StorageType.{unit}"))
    } else {
        SharedString::from(unit.to_owned())
    };
    tr_with("Portal.OtherSettingPage.Update.PerSecond", &[("unit", &name)])
}

/// The options of the bandwidth limit unit select: Kilobyte, Megabyte and Gigabyte per second, and the `stored` unit too when
/// a legacy file holds another one, so the select shows what is stored until the user picks one of the three.
pub fn limit_choices(stored: &str) -> Vec<Choice<String>> {
    let mut units: Vec<&str> = LIMIT_UNITS.to_vec();
    if !stored.is_empty() && !units.contains(&stored) {
        units.push(stored);
    }
    units
        .into_iter()
        .map(|unit| Choice::new(unit.to_owned(), per_second(unit)))
        .collect()
}

/// Whether the "How the Check Will be Performed" select is disabled: while Automatic Update is off, and while the service is
/// not reachable.
pub fn mode_disabled(auto: bool, state: ControlState) -> bool {
    !auto || state.disabled()
}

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

/// Where Copy ID puts the installation ID: the system clipboard in the app, a recorder in the tests (a test never writes the
/// maintainer's clipboard).
pub type ClipboardSink = Rc<dyn Fn(String, &mut App)>;

/// The sink the app uses: the system clipboard.
fn system_clipboard() -> ClipboardSink {
    Rc::new(|text, cx| cx.write_to_clipboard(ClipboardItem::new_string(text)))
}

/// The two data switches as the Data rows show them, (Share Usage Statistics, Automatic Error Reporting): while the service
/// has no answer both show off whatever the stored values are, and a toggle then stores the answer with the values shown
/// (D-42, planner proposal P12).
pub fn shown_data(settings: &PortalSettings) -> (bool, bool) {
    (
        settings.consent_answered && settings.telemetry_data,
        settings.consent_answered && settings.exception_data,
    )
}

/// The change a toggle of one data switch sends: both switches as shown, with the toggled one set to `value`.
pub fn data_change(settings: &PortalSettings, statistics: bool, value: bool) -> SettingChange {
    let (mut telemetry, mut exception) = shown_data(settings);
    if statistics {
        telemetry = value;
    } else {
        exception = value;
    }
    SettingChange::DataConsent { telemetry, exception }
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
    /// The Discord Refresh Interval field (60..=3600 seconds).
    discord_delay: NumberField,
    /// The Update Channel select.
    update_channel: ChoiceSelect<UpdateChannelType>,
    /// The Update Method select.
    update_method: ChoiceSelect<UpdateExtensionType>,
    /// The Download Bandwidth Limit field (0..=99999999).
    update_limit: NumberField,
    /// The unit select of the Download Bandwidth Limit.
    update_unit: ChoiceSelect<String>,
    /// The "How the Check Will be Performed" select.
    update_mode: ChoiceSelect<UpdateAutoType>,
    /// The read-only Internet Agent field.
    agent: Entity<InputState>,
    /// The read-only Installation ID field (D-43).
    installation_id: Entity<InputState>,
    /// Where Copy ID puts the ID.
    clipboard: ClipboardSink,
    /// The OS the page words itself for (`std::env::consts::OS`; a test may set another).
    os: &'static str,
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
        let discord_delay = NumberField::new(DISCORD_DELAY.0, DISCORD_DELAY.1, window, cx);
        let update_channel = choice_select(channel_choices(), None, window, cx);
        let update_method = choice_select(method_choices(), None, window, cx);
        let update_limit = NumberField::new(UPDATE_LIMIT.0, UPDATE_LIMIT.1, window, cx);
        let update_unit = choice_select(limit_choices(""), None, window, cx);
        let update_mode = choice_select(mode_choices(), None, window, cx);
        let agent = cx.new(|cx| InputState::new(window, cx));
        let installation_id = cx.new(|cx| InputState::new(window, cx));
        // Enter and leaving the field commit what was typed (UI-SPEC: not per keystroke).
        let port_commit = cx.subscribe_in(&port.state, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit_port(window, cx);
            }
        });
        let delay_commit = cx.subscribe_in(
            &discord_delay.state,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit_delay(window, cx);
                }
            },
        );
        let channel_pick = on_choice(&update_channel, window, cx, |this, value, _, _| {
            this.send_change(SettingChange::UpdateChannel(value));
        });
        let method_pick = on_choice(&update_method, window, cx, |this, value, _, _| {
            this.send_change(SettingChange::UpdateExtension(value));
        });
        let mode_pick = on_choice(&update_mode, window, cx, |this, value, _, _| {
            this.send_change(SettingChange::UpdateAutoType(value));
        });
        let unit_pick = on_choice(&update_unit, window, cx, |this, unit, window, cx| {
            this.pick_unit(unit, window, cx);
        });
        let limit_commit = cx.subscribe_in(
            &update_limit.state,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit_limit(window, cx);
                }
            },
        );
        Self {
            link,
            settings: None,
            connected: false,
            running: Vec::new(),
            screens,
            chosen: None,
            port,
            discord_delay,
            update_channel,
            update_method,
            update_limit,
            update_unit,
            update_mode,
            agent,
            installation_id,
            clipboard: system_clipboard(),
            os: std::env::consts::OS,
            _subscriptions: vec![
                subscription,
                port_commit,
                delay_commit,
                channel_pick,
                method_pick,
                mode_pick,
                unit_pick,
                limit_commit,
            ],
        }
    }

    /// The page as it is on the OS `os`, whatever machine the test runs on.
    #[cfg(test)]
    pub(crate) fn as_on(&mut self, os: &'static str) {
        self.os = os;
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
        self.discord_delay.show(settings.discord_delay, window, cx);
        self.show_update(settings, true, window, cx);
        let shown = SharedString::from(internet_agent_display(&settings.user_agent));
        self.agent.update(cx, |state, cx| state.set_value(shown, window, cx));
        self.show_installation_id(&settings.installation_id, window, cx);
        cx.notify();
    }

    /// The Installation ID field shows `id`.
    fn show_installation_id(&self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let shown = SharedString::from(id.to_owned());
        self.installation_id
            .update(cx, |state, cx| state.set_value(shown, window, cx));
    }

    /// The service replaced the settings view on its own (a new installation ID, D-43): the Data rows and the ID field show
    /// it.
    pub fn replace_settings(&mut self, settings: &PortalSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.settings = Some(settings.clone());
        self.show_installation_id(&settings.installation_id, window, cx);
        self.discord_delay.show(settings.discord_delay, window, cx);
        self.show_update(settings, true, window, cx);
        cx.notify();
    }

    /// The Update controls show `settings`: the unit select lists the stored unit too when it is none of the three the Portal
    /// offers, and the limit field shows the stored value when `with_limit` (a field the user is typing in keeps its text while
    /// another Update setting changes).
    fn show_update(&self, settings: &PortalSettings, with_limit: bool, window: &mut Window, cx: &mut Context<Self>) {
        set_choices(&self.update_channel, channel_choices(), window, cx);
        set_choices(&self.update_method, method_choices(), window, cx);
        set_choices(&self.update_mode, mode_choices(), window, cx);
        set_choices(
            &self.update_unit,
            limit_choices(&settings.update_limit_type),
            window,
            cx,
        );
        show_choice(&self.update_channel, &settings.update_channel, window, cx);
        show_choice(&self.update_method, &settings.update_extension, window, cx);
        show_choice(&self.update_mode, &settings.update_auto_type, window, cx);
        show_choice(&self.update_unit, &settings.update_limit_type, window, cx);
        if with_limit {
            self.update_limit.show(settings.update_limit_value, window, cx);
        }
    }

    /// Sends `change` unless the service is unreachable.
    fn send_change(&self, change: SettingChange) {
        if self.state() == ControlState::Enabled {
            self.link.send(PortalRequest::Change(change));
        }
    }

    /// The user picked a unit of the bandwidth limit: it goes out with the value the field shows (the stored one when the field
    /// is empty), as the one `UpdateLimit` change that stores both.
    fn pick_unit(&mut self, unit: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else { return };
        let (previous, stored) = (settings.update_limit_value, settings.update_limit_type.clone());
        if self.state() != ControlState::Enabled {
            let settings = settings.clone();
            self.show_update(&settings, true, window, cx);
            return;
        }
        let text = self.update_limit.state.read(cx).value();
        let value = commit_number(&text, UPDATE_LIMIT.0, UPDATE_LIMIT.1, previous);
        if (value, &unit) != (previous, &stored) {
            self.send_change(SettingChange::UpdateLimit { value, unit });
        }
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
            let running = prompted_engines(&self.running, setting, self.os);
            if should_prompt(setting, &committed, &stored, &running) {
                let engines = affected_engines(setting, &running);
                open_restart_prompt(setting, engines, self.link.clone(), window, cx);
            }
        }
        if matches!(change, SettingChange::DeveloperPort(_)) {
            self.port.show(settings.developer_port, window, cx);
        }
        if matches!(change, SettingChange::DiscordDelay(_)) {
            self.discord_delay.show(settings.discord_delay, window, cx);
        }
        if matches!(
            change,
            SettingChange::UpdateChannel(_)
                | SettingChange::UpdateExtension(_)
                | SettingChange::UpdateLimit { .. }
                | SettingChange::UpdateAuto(_)
                | SettingChange::UpdateAutoType(_)
        ) {
            self.show_update(
                settings,
                matches!(change, SettingChange::UpdateLimit { .. }),
                window,
                cx,
            );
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

    /// Commits the Refresh Interval field: the clamped value is shown and sent when it differs from the stored one; an empty
    /// field reverts, and so does a field that is disabled (Discord or its refresh is off).
    fn commit_delay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else { return };
        let previous = settings.discord_delay;
        let active = settings.discord_connect && settings.discord_refresh;
        if self.state() != ControlState::Enabled || !active {
            self.discord_delay.show(previous, window, cx);
            return;
        }
        if let Some(delay) = self.discord_delay.commit(previous, window, cx) {
            self.link
                .send(PortalRequest::Change(SettingChange::DiscordDelay(delay)));
        }
    }

    /// Commits the Download Bandwidth Limit field: the clamped value is shown and sent with the stored unit when it differs from
    /// the stored value; an empty field reverts, and so does a field of an unreachable service.
    fn commit_limit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else { return };
        let (previous, unit) = (settings.update_limit_value, settings.update_limit_type.clone());
        if self.state() != ControlState::Enabled {
            self.update_limit.show(previous, window, cx);
            return;
        }
        if let Some(value) = self.update_limit.commit(previous, window, cx) {
            self.send_change(SettingChange::UpdateLimit { value, unit });
        }
    }

    /// The Debugging Port field, for the live switch test.
    #[cfg(test)]
    pub fn port_state(&self) -> &Entity<gpui_kit::component::input::InputState> {
        &self.port.state
    }

    /// The language changed: the options of the Update selects are texts of the language, so they are set again and the
    /// selected values kept; the rest of the page draws its texts again.
    pub fn rebuild_labels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(settings) = self.settings.clone() {
            self.show_update(&settings, false, window, cx);
        }
        cx.notify();
    }

    /// The service reported what runs (Welcome and Runtime): the Screen select lists the monitors of the web wallpapers.
    pub fn set_runtime(&mut self, runtime: &RuntimeState, window: &mut Window, cx: &mut Context<Self>) {
        self.running.clone_from(&runtime.running_engines);
        if let DevToolsState::Choose(monitors) = open_devtools_state(&self.running, self.os) {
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
            || self
                .installation_id
                .read(cx)
                .focus_handle(cx)
                .contains_focused(window, cx)
    }

    /// Copy ID puts the ID on `sink` instead of the system clipboard.
    #[cfg(test)]
    pub fn set_clipboard(&mut self, sink: ClipboardSink) {
        self.clipboard = sink;
    }

    /// The Installation ID field, for the tests.
    #[cfg(test)]
    pub fn installation_field(&self) -> Entity<InputState> {
        self.installation_id.clone()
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
        match open_devtools_state(&self.running, self.os) {
            DevToolsState::Disabled | DevToolsState::InspectorOnly => None,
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
        let devtools = open_devtools_state(&self.running, self.os);
        // Why no wallpaper that runs can be opened, when none can: the button is off and this is its tooltip.
        let reason = match devtools {
            DevToolsState::Disabled => Some("Portal.OtherSettingPage.Developer.OpenDevTools.Disabled"),
            DevToolsState::InspectorOnly => Some("Portal.OtherSettingPage.Developer.InspectorTip"),
            DevToolsState::Single(_) | DevToolsState::Choose(_) => None,
        };
        let enabled = !state.disabled() && reason.is_none();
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
        let boxed = if let Some(key) = reason {
            let reason = tr(key);
            div()
                .id("open-devtools-box")
                .debug_selector(|| "open-devtools-box".to_owned())
                // A group of its own, so the reason is also the accessible description: the button takes none but its own
                // tooltip.
                .when(devtools == DevToolsState::InspectorOnly, |this| {
                    this.role(Role::Group).aria_description(reason.clone())
                })
                .tooltip(text_tooltip(reason.clone()))
                .child(button)
                .into_any_element()
        } else {
            div()
                .debug_selector(|| "open-devtools-box".to_owned())
                .child(button)
                .into_any_element()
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

    /// A data switch (Automatic Error Reporting or Share Usage Statistics): it shows what [`shown_data`] says and a toggle sends
    /// both switches as shown. The view tests find it by `id`.
    fn data_switch(&self, id: &'static str, statistics: bool, label: SharedString, cx: &mut Context<Self>) -> Div {
        let (telemetry, exception) = self.settings.as_ref().map_or((false, false), shown_data);
        let checked = if statistics { telemetry } else { exception };
        div().flex_none().debug_selector(move || id.to_owned()).child(
            Switch::new(id)
                .checked(checked)
                .disabled(self.state().disabled())
                .accessibility_label(label)
                .on_click(cx.listener(move |this, value: &bool, _, _| this.change_data(statistics, *value))),
        )
    }

    /// Sends the answer a toggle of a data switch stands for.
    fn change_data(&self, statistics: bool, value: bool) {
        if self.state() != ControlState::Enabled {
            return;
        }
        if let Some(settings) = &self.settings {
            self.link
                .send(PortalRequest::Change(data_change(settings, statistics, value)));
        }
    }

    /// A switch of the Hook group: it shows `checked`, is disabled while `off` (or the service is unreachable) and sends the
    /// change `make` builds from its new value. The view tests find it by `id`.
    fn hook_switch(
        &self,
        id: &'static str,
        checked: bool,
        off: bool,
        label: SharedString,
        make: fn(bool) -> SettingChange,
        cx: &mut Context<Self>,
    ) -> Div {
        div().flex_none().debug_selector(move || id.to_owned()).child(
            Switch::new(id)
                .checked(checked)
                .disabled(self.state().disabled() || off)
                .accessibility_label(label)
                .on_click(cx.listener(move |this, value: &bool, _, _| {
                    if this.state() == ControlState::Enabled {
                        this.link.send(PortalRequest::Change(make(*value)));
                    }
                })),
        )
    }

    /// The Hook group (SVC-02, UI-04): Discord with Connection Refresh and Refresh Interval in its footer and the hint that no
    /// theme name is ever shown. Refresh waits for Discord, and the interval for both switches.
    fn hook_group(&self, cx: &mut Context<Self>) -> AnyElement {
        let (connect, refresh) = self.settings.as_ref().map_or((false, false), |settings| {
            (settings.discord_connect, settings.discord_refresh)
        });
        let both = connect && refresh;
        let row = SettingRow::new(
            tr("Portal.OtherSettingPage.DiscordHook"),
            Some(tr("Portal.OtherSettingPage.DiscordHook.Description")),
        )
        .control(
            self.hook_switch(
                "discord-connect",
                connect,
                false,
                label_text("Portal.OtherSettingPage.DiscordHook"),
                SettingChange::DiscordConnect,
                cx,
            ),
            40.,
        )
        .footer(footer_line(
            label_text("Portal.OtherSettingPage.DiscordHook.DiscordRefresh"),
            self.hook_switch(
                "discord-refresh",
                refresh,
                !connect,
                label_text("Portal.OtherSettingPage.DiscordHook.DiscordRefresh"),
                SettingChange::DiscordRefresh,
                cx,
            ),
        ))
        .footer(footer_line(
            label_text("Portal.OtherSettingPage.DiscordHook.DiscordDelay"),
            div()
                .w(px(NUMBER_WIDTH))
                .debug_selector(|| "discord-delay".to_owned())
                .child(Input::new(&self.discord_delay.state).disabled(self.state().disabled() || !both)),
        ))
        .footer(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(tr("Portal.OtherSettingPage.DiscordHook.Hint")),
        )
        .state(self.state())
        .build(cx);
        super::group(tr("Portal.Area.Hook"), vec![row])
    }

    /// Puts the installation ID on the clipboard and says so.
    fn copy_id(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else { return };
        if settings.installation_id.is_empty() {
            return;
        }
        (self.clipboard)(settings.installation_id.clone(), cx);
        toast::show_info(tr("Portal.OtherSettingPage.InstallationId.Copied"), window, cx);
    }

    /// The Data group (D-42, D-43): the two switches with their hints and the Installation ID row. Both switches show off
    /// until the service has an answer.
    fn data_group(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let state = self.state();
        let report = SettingRow::new(
            tr("Portal.OtherSettingPage.ReportData"),
            Some(tr("Portal.OtherSettingPage.ReportData.Description")),
        )
        .control(
            self.data_switch(
                "data-report",
                false,
                label_text("Portal.OtherSettingPage.ReportData"),
                cx,
            ),
            40.,
        )
        .footer(
            div()
                .text_xs()
                .text_color(muted)
                .child(tr("Portal.OtherSettingPage.ReportData.Hint")),
        )
        .state(state)
        .build(cx);
        let statistics = SettingRow::new(
            tr("Portal.OtherSettingPage.StatisticsData"),
            Some(tr("Portal.OtherSettingPage.StatisticsData.Description")),
        )
        .control(
            self.data_switch(
                "data-statistics",
                true,
                label_text("Portal.OtherSettingPage.StatisticsData"),
                cx,
            ),
            40.,
        )
        .footer(
            div()
                .text_xs()
                .text_color(muted)
                .child(tr("Portal.OtherSettingPage.StatisticsData.Hint")),
        )
        .footer(div().text_xs().text_color(muted).child(tr("Portal.Consent.SearchText")))
        .state(state)
        .build(cx);

        let has_id = self
            .settings
            .as_ref()
            .is_some_and(|settings| !settings.installation_id.is_empty());
        let enabled = !state.disabled() && has_id;
        let field = div()
            .id("installation-id-box")
            .w_full()
            .child(Input::new(&self.installation_id).readonly(true));
        let buttons = crate::theme::row()
            .w_full()
            .gap_2()
            .justify_flex_end()
            .child(
                Button::new("installation-id-copy")
                    .debug_selector(|| "installation-id-copy".to_string())
                    .outline()
                    .label(tr("Portal.OtherSettingPage.InstallationId.Copy"))
                    .disabled(!enabled)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.copy_id(window, cx))),
            )
            .child(
                Button::new("installation-id-new")
                    .debug_selector(|| "installation-id-new".to_string())
                    .outline()
                    .label(tr("Portal.OtherSettingPage.InstallationId.New"))
                    .disabled(!enabled)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        open_new_id_question(this.link.clone(), window, cx);
                    })),
            );
        let id_row = SettingRow::new(
            tr("Portal.OtherSettingPage.InstallationId"),
            Some(tr("Portal.OtherSettingPage.InstallationId.Description")),
        )
        .footer(field)
        .footer(buttons)
        .state(state)
        .build(cx);
        super::group(tr("Portal.Area.Data"), vec![report, statistics, id_row])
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
            Some(full) => field.tooltip(own_direction_tooltip(&full)).into_any_element(),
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

    /// The Update group (SVC-03, UI-04): Update Channel, Update Method with the Download Bandwidth Limit in its footer, and
    /// Automatic Update with the footer select of how the check is performed. Update Module and Update Server are not rows
    /// (D-13, D-020). The controls show what the service reported; the mode select waits for Automatic Update.
    fn update_group(&self, cx: &mut Context<Self>) -> AnyElement {
        let disabled = self.state().disabled();
        let auto = self.settings.as_ref().is_some_and(|settings| settings.update_auto);
        let boxed = |name: &'static str, element: AnyElement| {
            div()
                .flex_none()
                .debug_selector(move || name.to_owned())
                .child(element)
                .into_any_element()
        };
        let channel = SettingRow::new(
            tr("Portal.OtherSettingPage.Channel"),
            Some(tr("Portal.OtherSettingPage.Channel.Description")),
        )
        .control(
            boxed("update-channel", select_box(&self.update_channel, disabled)),
            SELECT_WIDTH,
        )
        .state(self.state())
        .build(cx);
        let limit = crate::theme::row()
            .gap_2()
            .child(
                div()
                    .w(px(NUMBER_WIDTH))
                    .debug_selector(|| "update-limit".to_owned())
                    .child(Input::new(&self.update_limit.state).disabled(disabled)),
            )
            .child(boxed("update-unit", select_box(&self.update_unit, disabled)));
        let method = SettingRow::new(
            tr("Portal.OtherSettingPage.Update"),
            Some(tr("Portal.OtherSettingPage.Update.Description")),
        )
        .control(
            boxed("update-method", select_box(&self.update_method, disabled)),
            SELECT_WIDTH,
        )
        .footer(footer_line(label_text("Portal.OtherSettingPage.Update.Limit"), limit))
        .state(self.state())
        .build(cx);
        let automatic = SettingRow::new(
            tr("Portal.OtherSettingPage.Auto"),
            Some(tr("Portal.OtherSettingPage.Auto.Description")),
        )
        .control(
            self.hook_switch(
                "update-auto",
                auto,
                false,
                label_text("Portal.OtherSettingPage.Auto"),
                SettingChange::UpdateAuto,
                cx,
            ),
            40.,
        )
        .footer(footer_line(
            label_text("Portal.OtherSettingPage.Auto.Update"),
            boxed(
                "update-mode",
                select_box(&self.update_mode, mode_disabled(auto, self.state())),
            ),
        ))
        .state(self.state())
        .build(cx);
        super::group(tr("Portal.Area.Update"), vec![channel, method, automatic])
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
    /// the note that DevTools never open by themselves and the Open DevTools button. macOS says under the port which engine
    /// it applies to, and under the button how a WKWebView wallpaper is inspected (D-22).
    fn developer_group(&self, cx: &mut Context<Self>) -> AnyElement {
        let port = self.settings.as_ref().map_or(0, |settings| settings.developer_port);
        let mac = self.os == "macos";
        let muted = cx.theme().muted_foreground;
        let note = |key: &str| div().text_xs().text_color(muted).child(tr(key));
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
        ));
        if mac {
            row = row.footer(note("Portal.OtherSettingPage.Developer.PortNote"));
        }
        row = row
            .footer(info_alert(hint_text(port), cx))
            .footer(note("Portal.OtherSettingPage.Developer.OpenDevTools.Note"))
            .state(self.state());
        for line in self.open_devtools_lines(cx) {
            row = row.footer(line);
        }
        if mac {
            row = row.footer(note("Portal.OtherSettingPage.Developer.WebKitNote"));
        }
        super::group(tr("Portal.Area.Developer"), vec![row.build(cx)])
    }
}

impl Render for OtherPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        super::column(
            "settings-other",
            vec![
                self.data_group(cx),
                self.hook_group(cx),
                self.priority_group(cx),
                self.update_group(cx),
                self.developer_group(cx),
            ],
        )
    }
}

/// The legacy keys of the rows this page shows, in the order of its rows (`rows::SETTING_ROWS` is checked against it).
#[cfg(test)]
pub const KEYS: &[&str] = &[
    "Portal.OtherSettingPage.ReportData",
    "Portal.OtherSettingPage.StatisticsData",
    "Portal.OtherSettingPage.InstallationId",
    "Portal.OtherSettingPage.DiscordHook",
    "Portal.OtherSettingPage.DiscordHook.DiscordRefresh",
    "Portal.OtherSettingPage.DiscordHook.DiscordDelay",
    "Portal.OtherSettingPage.Agent",
    "Portal.OtherSettingPage.Channel",
    "Portal.OtherSettingPage.Update",
    "Portal.OtherSettingPage.Update.Limit",
    "Portal.OtherSettingPage.Auto",
    "Portal.OtherSettingPage.Auto.Update",
    "Portal.OtherSettingPage.Developer",
    "Portal.OtherSettingPage.Developer.DeveloperMode",
    "Portal.OtherSettingPage.Developer.DeveloperPort",
];

#[cfg(test)]
mod tests {
    use sucrose_core::settings::EngineType::{CefSharpLive, MpvPlayerLive, WebViewLive};
    use sucrose_core::settings::{UpdateAutoType, UpdateChannelType, UpdateExtensionType};

    use gpui_kit::component::{WindowExt as _, input::SelectAll};
    use gpui_kit::{Focusable as _, Modifiers, SharedString, px, size};
    use sucrose_core::language::{Language, Source};
    use sucrose_ipc::portal::{PortalRequest, PortalSettings, RuleState, RuntimeState, SettingChange};

    use super::{
        AGENT_MAX_CHARS, DevToolsState, OtherPage, hint_text, internet_agent_display, label_text, open_devtools_state,
        prompted_engines, restart_trigger, screen_label,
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
        assert_eq!(open_devtools_state(&[], "windows"), DevToolsState::Disabled);
        assert_eq!(
            open_devtools_state(&running(&[("D1", MpvPlayerLive), ("D2", MpvPlayerLive)]), "windows"),
            DevToolsState::Disabled
        );
    }

    #[test]
    fn other_open_devtools_targets_the_only_web_wallpaper_directly() {
        assert_eq!(
            open_devtools_state(&running(&[("D1", CefSharpLive)]), "windows"),
            DevToolsState::Single("D1".to_owned())
        );
        // Another engine's wallpaper does not make a Screen select necessary.
        assert_eq!(
            open_devtools_state(&running(&[("D1", MpvPlayerLive), ("D2", WebViewLive)]), "windows"),
            DevToolsState::Single("D2".to_owned())
        );
    }

    #[test]
    fn other_open_devtools_asks_for_the_screen_when_several_web_wallpapers_run() {
        assert_eq!(
            open_devtools_state(
                &running(&[("D1", CefSharpLive), ("D3", CefSharpLive), ("D1", CefSharpLive)]),
                "windows"
            ),
            DevToolsState::Choose(vec!["D1".to_owned(), "D3".to_owned()]),
            "a monitor is listed once, in the service's order"
        );
    }

    /// A connected page as it is on `os` with the default settings and the wallpapers `list` running.
    fn developer_page<'a>(
        cx: &'a mut gpui_kit::TestAppContext,
        os: &'static str,
        list: &[(&str, sucrose_core::settings::EngineType)],
    ) -> (
        gpui_kit::Entity<OtherPage>,
        &'a mut gpui_kit::VisualTestContext,
        crossbeam_channel::Receiver<PortalRequest>,
    ) {
        cx.update(gpui_kit::init);
        let (link, queue) = ServiceLink::recording();
        let (page, window) = cx.add_window_view(move |window, cx| OtherPage::new(link, window, cx));
        let runtime = RuntimeState {
            selected: None,
            running: true,
            rule: RuleState::None,
            rule_condition: None,
            library_moving: false,
            tray_visible: false,
            running_engines: running(list),
            displays: Vec::new(),
        };
        page.update_in(window, |page, window, cx| {
            page.as_on(os);
            page.set_connected(true, cx);
            page.load(&settings(), window, cx);
            page.set_runtime(&runtime, window, cx);
        });
        window.simulate_resize(size(px(900.), px(3000.)));
        window.run_until_parked();
        let _ = queue.try_iter().count();
        (page, window, queue)
    }

    /// The keys of one frame of `page`, drawn again.
    fn drawn_keys(page: &gpui_kit::Entity<OtherPage>, window: &mut gpui_kit::VisualTestContext) -> Vec<String> {
        test_log::start();
        page.update_in(window, |_, _, cx| cx.notify());
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        test_log::take().into_iter().map(|(key, _)| key).collect()
    }

    /// Presses the Open DevTools button where it was drawn last and returns what the page sent.
    fn press_open_devtools(
        window: &mut gpui_kit::VisualTestContext,
        queue: &crossbeam_channel::Receiver<PortalRequest>,
    ) -> Vec<PortalRequest> {
        let at = window
            .debug_bounds("open-devtools-box")
            .expect("Open DevTools")
            .center();
        window.simulate_click(at, Modifiers::none());
        window.run_until_parked();
        queue.try_iter().collect()
    }

    const TIP: &str = "Portal.OtherSettingPage.Developer.InspectorTip";
    const NOTES: [&str; 2] = [
        "Portal.OtherSettingPage.Developer.PortNote",
        "Portal.OtherSettingPage.Developer.WebKitNote",
    ];

    #[gpui_kit::test]
    fn other_open_devtools_is_disabled_for_wkwebview_alone_on_macos(cx: &mut gpui_kit::TestAppContext) {
        assert_eq!(open_devtools_state(&[], "macos"), DevToolsState::Disabled);
        assert_eq!(
            open_devtools_state(&running(&[("D1", WebViewLive), ("D2", MpvPlayerLive)]), "macos"),
            DevToolsState::InspectorOnly
        );
        assert_eq!(
            open_devtools_state(&running(&[("D1", WebViewLive), ("D2", CefSharpLive)]), "macos"),
            DevToolsState::Single("D2".to_owned())
        );
        assert_eq!(
            open_devtools_state(
                &running(&[("D1", WebViewLive), ("D2", CefSharpLive), ("D3", CefSharpLive)]),
                "macos"
            ),
            DevToolsState::Choose(vec!["D2".to_owned(), "D3".to_owned()]),
            "the Screen select lists the CEF wallpapers only"
        );
        // WKWebView has no debugging port: a new one is asked about the CEF wallpapers only.
        let both = running(&[("D1", WebViewLive), ("D2", CefSharpLive)]);
        assert_eq!(
            prompted_engines(&both, RestartSetting::DeveloperPort, "macos"),
            [CefSharpLive]
        );
        assert_eq!(
            prompted_engines(&both, RestartSetting::DeveloperMode, "macos"),
            [WebViewLive, CefSharpLive]
        );
        assert_eq!(
            prompted_engines(&both, RestartSetting::DeveloperPort, "windows"),
            [WebViewLive, CefSharpLive]
        );

        let (page, window, queue) = developer_page(cx, "macos", &[("D1", WebViewLive)]);
        let drawn = drawn_keys(&page, window);
        for key in [TIP, NOTES[0], NOTES[1]] {
            assert!(drawn.iter().any(|drawn| drawn == key), "{key}: {drawn:?}");
        }
        assert!(
            !drawn
                .iter()
                .any(|key| key == "Portal.OtherSettingPage.Developer.OpenDevTools.Disabled"),
            "{drawn:?}"
        );
        assert_eq!(press_open_devtools(window, &queue), [], "the button is off");

        // A CEF wallpaper beside it: the button opens its tools.
        page.update_in(window, |page, _, _| {
            page.running = running(&[("D1", WebViewLive), ("D2", CefSharpLive)])
        });
        let drawn = drawn_keys(&page, window);
        assert!(!drawn.iter().any(|key| key == TIP), "{drawn:?}");
        assert_eq!(
            press_open_devtools(window, &queue),
            [PortalRequest::OpenDevTools {
                monitor: "D2".to_owned()
            }]
        );
    }

    #[gpui_kit::test]
    fn other_open_devtools_counts_both_web_engines_on_windows(cx: &mut gpui_kit::TestAppContext) {
        for os in ["windows", "linux"] {
            assert_eq!(
                open_devtools_state(&running(&[("D1", WebViewLive)]), os),
                DevToolsState::Single("D1".to_owned()),
                "{os}"
            );
            assert_eq!(
                open_devtools_state(&running(&[("D1", WebViewLive), ("D2", CefSharpLive)]), os),
                DevToolsState::Choose(vec!["D1".to_owned(), "D2".to_owned()]),
                "{os}"
            );
        }
        let (page, window, queue) = developer_page(cx, "windows", &[("D1", WebViewLive)]);
        for os in ["windows", "linux"] {
            page.update_in(window, |page, _, _| page.as_on(os));
            let drawn = drawn_keys(&page, window);
            assert!(
                drawn
                    .iter()
                    .any(|key| key == "Portal.OtherSettingPage.Developer.OpenDevTools.Note"),
                "{os}: {drawn:?}"
            );
            for key in [TIP, NOTES[0], NOTES[1]] {
                assert!(!drawn.iter().any(|drawn| drawn == key), "{os} {key}: {drawn:?}");
            }
        }
        assert_eq!(
            press_open_devtools(window, &queue),
            [PortalRequest::OpenDevTools {
                monitor: "D1".to_owned()
            }]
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
            page.update_in(window, |page, window, cx| page.rebuild_labels(window, cx));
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

    /// The pieces of a Data page test: the page, its window, the requests it sends and what Copy ID handed to the clipboard.
    type DataPage<'a> = (
        gpui_kit::Entity<OtherPage>,
        &'a mut gpui_kit::VisualTestContext,
        crossbeam_channel::Receiver<sucrose_ipc::portal::PortalRequest>,
        std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    );

    /// The page on a recording link and a recording clipboard, in a window with a Root (toasts and dialogs need one), loaded
    /// with `settings` on a connected link when `connected`. The requests of the setup are read.
    fn data_page<'a>(cx: &'a mut gpui_kit::TestAppContext, settings: &PortalSettings, connected: bool) -> DataPage<'a> {
        use gpui_kit::AppContext as _;
        cx.update(gpui_kit::init);
        let (link, queue) = ServiceLink::recording();
        let slot: std::rc::Rc<std::cell::RefCell<Option<gpui_kit::Entity<OtherPage>>>> = std::rc::Rc::default();
        let handed = slot.clone();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let page = cx.new(|cx| OtherPage::new(link, window, cx));
            *handed.borrow_mut() = Some(page.clone());
            gpui_kit::base::Root::new(page, window, cx)
        });
        let page = slot.borrow().clone().expect("the page was built with the window");
        let copied: std::rc::Rc<std::cell::RefCell<Vec<String>>> = std::rc::Rc::default();
        let recorder = copied.clone();
        page.update_in(window, |page, window, cx| {
            // A test never writes the system clipboard.
            page.set_clipboard(std::rc::Rc::new(move |text, _| recorder.borrow_mut().push(text)));
            page.set_connected(connected, cx);
            page.load(settings, window, cx);
        });
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        let _ = queue.try_iter().count();
        (page, window, queue, copied)
    }

    /// Presses the element marked `name` in its middle (a press in the GPUI test window never reaches the OS).
    fn press(window: &mut gpui_kit::VisualTestContext, name: &'static str) {
        let at = window
            .debug_bounds(name)
            .unwrap_or_else(|| panic!("no element marked {name}"))
            .center();
        window.simulate_click(at, gpui_kit::Modifiers::none());
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// The answers to the data question that `queue` holds.
    fn answers(queue: &crossbeam_channel::Receiver<sucrose_ipc::portal::PortalRequest>) -> Vec<SettingChange> {
        queue
            .try_iter()
            .filter_map(|request| match request {
                sucrose_ipc::portal::PortalRequest::Change(change @ SettingChange::DataConsent { .. }) => Some(change),
                _ => None,
            })
            .collect()
    }

    #[gpui_kit::test]
    fn other_data_rows_show_off_until_answered_and_a_toggle_answers(cx: &mut gpui_kit::TestAppContext) {
        // No answer yet: both switches show off whatever is stored, and a toggle stores the answer with the values shown.
        let stored = PortalSettings {
            telemetry_data: true,
            exception_data: true,
            consent_answered: false,
            ..settings()
        };
        assert_eq!(super::shown_data(&stored), (false, false));
        let (_page, window, queue, _copied) = data_page(cx, &stored, true);
        press(window, "data-statistics");
        assert_eq!(
            answers(&queue),
            [SettingChange::DataConsent {
                telemetry: true,
                exception: false
            }],
            "the Automatic Error Reporting switch showed off, so it is sent off"
        );
        press(window, "data-report");
        assert_eq!(
            answers(&queue),
            [SettingChange::DataConsent {
                telemetry: false,
                exception: true
            }]
        );

        // Answered: the switches show the stored values and a toggle sends both.
        let answered = PortalSettings {
            telemetry_data: true,
            exception_data: false,
            consent_answered: true,
            ..settings()
        };
        assert_eq!(super::shown_data(&answered), (true, false));
        let (page, window, queue, _copied) = data_page(cx, &answered, true);
        press(window, "data-report");
        assert_eq!(
            answers(&queue),
            [SettingChange::DataConsent {
                telemetry: true,
                exception: true
            }]
        );
        press(window, "data-statistics");
        assert_eq!(
            answers(&queue),
            [SettingChange::DataConsent {
                telemetry: false,
                exception: false
            }]
        );

        // A refused answer: the page is told the unchanged settings and shows the broadcast values again (UI-SPEC E2 error;
        // the toast is the Portal's).
        page.update_in(window, |page, window, cx| {
            page.on_setting(
                &answered,
                &SettingChange::DataConsent {
                    telemetry: false,
                    exception: false,
                },
                window,
                cx,
            );
        });
        assert_eq!(
            page.read_with(window, |page, _| page.settings.as_ref().map(super::shown_data)),
            Some((true, false)),
            "the switches show the broadcast values"
        );

        // While the service is unreachable the switches do not answer, and before the settings arrive they are skeletons.
        let (_page, window, queue, _copied) = data_page(cx, &answered, false);
        press(window, "data-statistics");
        assert!(answers(&queue).is_empty(), "a disabled switch sends nothing");
        cx.update(gpui_kit::init);
        let (link, _queue) = ServiceLink::recording();
        let (_page, window) = cx.add_window_view(move |window, cx| OtherPage::new(link, window, cx));
        window.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            window.debug_bounds("data-statistics").is_none() && window.debug_bounds("data-report").is_none(),
            "loading: no switch yet"
        );
    }

    /// The setting changes `queue` holds.
    fn changes(queue: &crossbeam_channel::Receiver<sucrose_ipc::portal::PortalRequest>) -> Vec<SettingChange> {
        queue
            .try_iter()
            .filter_map(|request| match request {
                sucrose_ipc::portal::PortalRequest::Change(change) => Some(change),
                _ => None,
            })
            .collect()
    }

    #[gpui_kit::test]
    fn other_hook_rows_save_discord_refresh_and_the_interval(cx: &mut gpui_kit::TestAppContext) {
        let stored = PortalSettings {
            discord_connect: true,
            discord_refresh: true,
            discord_delay: 120,
            ..settings()
        };
        let (page, window, queue, _copied) = data_page(cx, &stored, true);

        // Both switches save their change under their own setting.
        press(window, "discord-refresh");
        assert_eq!(changes(&queue), [SettingChange::DiscordRefresh(false)]);
        press(window, "discord-connect");
        assert_eq!(changes(&queue), [SettingChange::DiscordConnect(false)]);

        // The interval clamps to 60..3600 and is sent only when it differs from the stored one.
        let commit = |window: &mut gpui_kit::VisualTestContext, text: &'static str| {
            page.update_in(window, |page, window, cx| {
                page.discord_delay
                    .state
                    .update(cx, |state, cx| state.set_value(text, window, cx));
                page.commit_delay(window, cx);
            });
        };
        commit(window, "5000");
        assert_eq!(changes(&queue), [SettingChange::DiscordDelay(3600)]);
        commit(window, "30");
        assert_eq!(changes(&queue), [SettingChange::DiscordDelay(60)]);
        commit(window, "120");
        assert!(changes(&queue).is_empty(), "the stored value is not sent again");
        commit(window, "");
        assert!(changes(&queue).is_empty(), "an empty field reverts");
        assert_eq!(
            page.read_with(window, |page, cx| page.discord_delay.state.read(cx).value()),
            "120"
        );

        // While either switch is off the interval is disabled: nothing is sent and the stored value shows again.
        let off = PortalSettings {
            discord_refresh: false,
            ..stored.clone()
        };
        page.update_in(window, |page, window, cx| page.replace_settings(&off, window, cx));
        commit(window, "300");
        assert!(changes(&queue).is_empty(), "disabled: nothing is sent");
        assert_eq!(
            page.read_with(window, |page, cx| page.discord_delay.state.read(cx).value()),
            "120"
        );
        let no_discord = PortalSettings {
            discord_connect: false,
            ..stored
        };
        page.update_in(window, |page, window, cx| {
            page.replace_settings(&no_discord, window, cx)
        });
        commit(window, "300");
        assert!(changes(&queue).is_empty(), "Discord off: nothing is sent");

        // The switches do not answer while the service is unreachable.
        let (_page, window, queue, _copied) = data_page(cx, &no_discord, false);
        press(window, "discord-connect");
        assert!(changes(&queue).is_empty(), "a disabled switch sends nothing");
    }

    #[gpui_kit::test]
    fn other_installation_id_copies_and_a_new_id_asks_first(cx: &mut gpui_kit::TestAppContext) {
        use sucrose_ipc::portal::PortalRequest;
        // A made-up ID: no real installation ID is ever written into a test.
        const ID: &str = "00000000-0000-4000-8000-000000000001";
        const NEW_ID: &str = "00000000-0000-4000-8000-000000000002";
        let stored = PortalSettings {
            installation_id: ID.to_owned(),
            consent_answered: true,
            ..settings()
        };
        let (page, window, queue, copied) = data_page(cx, &stored, true);
        let field = page.read_with(window, |page, _| page.installation_field());
        assert_eq!(field.read_with(window, |state, _| state.value()).as_ref(), ID);

        // Copy ID hands the ID to the clipboard and says so.
        let toasts =
            |window: &mut gpui_kit::VisualTestContext| window.update(|window, cx| window.notifications(cx).len());
        press(window, "installation-id-copy");
        assert_eq!(
            *copied.borrow(),
            [ID.to_owned()],
            "the text handed to the clipboard call"
        );
        assert_eq!(toasts(window), 1, "the toast says the ID was copied");

        // Make New ID asks first; Keep Current ID sends nothing.
        let settle = |window: &mut gpui_kit::VisualTestContext| {
            window.run_until_parked();
            window.executor().advance_clock(std::time::Duration::from_secs(1));
            window.run_until_parked();
            window.update(|window, cx| window.draw(cx).clear(cx));
            window.run_until_parked();
        };
        press(window, "installation-id-new");
        settle(window);
        assert!(
            window.update(|window, cx| window.has_active_dialog(cx)),
            "the question is open"
        );
        assert!(
            queue
                .try_iter()
                .all(|request| request != PortalRequest::NewInstallationId),
            "asking sends nothing"
        );
        press(window, "new-id-keep");
        settle(window);
        assert!(
            !window.update(|window, cx| window.has_active_dialog(cx)),
            "Keep Current ID closes it"
        );
        assert!(
            queue
                .try_iter()
                .all(|request| request != PortalRequest::NewInstallationId)
        );

        // Escape keeps the ID too.
        press(window, "installation-id-new");
        settle(window);
        window.simulate_keystrokes("escape");
        settle(window);
        assert!(
            queue
                .try_iter()
                .all(|request| request != PortalRequest::NewInstallationId)
        );

        // Make New ID sends the one request, after the question.
        press(window, "installation-id-new");
        settle(window);
        press(window, "new-id-confirm");
        let sent: Vec<PortalRequest> = queue.try_iter().collect();
        assert_eq!(sent, [PortalRequest::NewInstallationId]);

        // The service answers with the new view: the field shows the new ID, and nothing was copied again.
        let renewed = PortalSettings {
            installation_id: NEW_ID.to_owned(),
            ..stored
        };
        page.update_in(window, |page, window, cx| page.replace_settings(&renewed, window, cx));
        assert_eq!(field.read_with(window, |state, _| state.value()).as_ref(), NEW_ID);
        assert_eq!(copied.borrow().len(), 1);
    }

    /// Settings with every Update control away from its legacy default, for the Update group tests.
    fn update_settings() -> PortalSettings {
        PortalSettings {
            update_channel: UpdateChannelType::Release,
            update_extension: UpdateExtensionType::Executable,
            update_limit_value: 7,
            update_limit_type: "Gigabyte".to_owned(),
            update_auto: true,
            update_auto_type: UpdateAutoType::SemiSilent,
            ..settings()
        }
    }

    /// Confirms `value` in `select` the way a click on its option does.
    fn pick<T: Clone + PartialEq + 'static>(
        window: &mut gpui_kit::VisualTestContext,
        select: &super::ChoiceSelect<T>,
        value: T,
    ) {
        use gpui_kit::component::select::SelectEvent;
        select.update(window, |_, cx| cx.emit(SelectEvent::Confirm(Some(value))));
        window.run_until_parked();
    }

    /// The value `select` shows.
    fn shown<T: Clone + PartialEq + 'static>(
        window: &mut gpui_kit::VisualTestContext,
        select: &super::ChoiceSelect<T>,
    ) -> Option<T> {
        select.read_with(window, |state, _| state.selected_value().cloned())
    }

    /// The texts a select offers, as a listener hears them.
    fn titles<T: Clone + PartialEq + 'static>(choices: &[super::Choice<T>]) -> Vec<String> {
        use gpui_kit::component::select::SelectItem as _;
        choices.iter().map(|choice| choice.title().to_string()).collect()
    }

    #[test]
    fn other_update_options_read_as_the_legacy_texts() {
        assert_eq!(titles(&super::channel_choices()), ["Default", "Developer"]);
        assert_eq!(
            titles(&super::method_choices()),
            ["Compressed (.7z)", "Executable (.exe)"]
        );
        assert_eq!(
            titles(&super::mode_choices()),
            [
                "Visible",
                "Sometimes Visible",
                "Update Invisible",
                "Completely Invisible"
            ]
        );
        assert_eq!(
            titles(&super::limit_choices("Megabyte")),
            ["Kilobyte per second", "Megabyte per second", "Gigabyte per second"]
        );
        // A legacy unit the Portal does not offer is listed after the three until the user picks one of them.
        assert_eq!(
            titles(&super::limit_choices("Terabyte")),
            [
                "Kilobyte per second",
                "Megabyte per second",
                "Gigabyte per second",
                "Terabyte per second"
            ]
        );
        assert!(super::mode_disabled(false, super::ControlState::Enabled));
        assert!(!super::mode_disabled(true, super::ControlState::Enabled));
        assert!(super::mode_disabled(true, super::ControlState::Disabled));
        assert!(super::mode_disabled(true, super::ControlState::Loading));
    }

    #[gpui_kit::test]
    fn other_update_group_draws_its_rows_in_the_legacy_order(cx: &mut gpui_kit::TestAppContext) {
        let (_page, window, _queue, _copied) = data_page(cx, &update_settings(), true);
        test_log::start();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        let log = test_log::take();
        let drawn = crate::settings::rows::drawn(&log);
        let update = [
            "Portal.OtherSettingPage.Channel",
            "Portal.OtherSettingPage.Update",
            "Portal.OtherSettingPage.Update.Limit",
            "Portal.OtherSettingPage.Auto",
            "Portal.OtherSettingPage.Auto.Update",
        ];
        let first = drawn
            .iter()
            .position(|key| *key == update[0])
            .expect("the Update group is drawn");
        assert_eq!(
            drawn[first..first + 5],
            update,
            "in the legacy order, with nothing between"
        );
        let before = drawn.iter().position(|key| *key == "Portal.OtherSettingPage.Agent");
        let after = drawn.iter().position(|key| *key == "Portal.OtherSettingPage.Developer");
        assert!(before.is_some_and(|at| at < first), "after Priority: {drawn:?}");
        assert!(after.is_some_and(|at| at > first + 4), "before Developer: {drawn:?}");
        // The rows of Update Module and Update Server are not drawn (D-13, D-020).
        for hidden in ["Portal.OtherSettingPage.Module", "Portal.OtherSettingPage.Server"] {
            assert!(!drawn.contains(&hidden), "{hidden}");
        }
        // The footer label of the limit is the legacy text without its colon.
        assert!(
            log.iter()
                .any(|(note, text)| note == crate::settings::row::SHOWN_NOTE && text == "Download Bandwidth Limit"),
            "{log:?}"
        );
        for name in [
            "update-channel",
            "update-method",
            "update-limit",
            "update-unit",
            "update-auto",
            "update-mode",
        ] {
            assert!(window.debug_bounds(name).is_some(), "no {name}");
        }
    }

    #[gpui_kit::test]
    fn other_update_channel_method_and_mode_send_their_changes(cx: &mut gpui_kit::TestAppContext) {
        let (page, window, queue, _copied) = data_page(cx, &update_settings(), true);
        let (channel, method, mode) = page.read_with(window, |page, _| {
            (
                page.update_channel.clone(),
                page.update_method.clone(),
                page.update_mode.clone(),
            )
        });
        // The controls show what the service reported.
        assert_eq!(shown(window, &channel), Some(UpdateChannelType::Release));
        assert_eq!(shown(window, &method), Some(UpdateExtensionType::Executable));
        assert_eq!(shown(window, &mode), Some(UpdateAutoType::SemiSilent));

        pick(window, &channel, UpdateChannelType::PreRelease);
        assert_eq!(
            changes(&queue),
            [SettingChange::UpdateChannel(UpdateChannelType::PreRelease)]
        );
        pick(window, &method, UpdateExtensionType::Compressed);
        assert_eq!(
            changes(&queue),
            [SettingChange::UpdateExtension(UpdateExtensionType::Compressed)]
        );
        pick(window, &mode, UpdateAutoType::CompleteSilent);
        assert_eq!(
            changes(&queue),
            [SettingChange::UpdateAutoType(UpdateAutoType::CompleteSilent)]
        );
        // The switch is far down the page: the window is tall enough to show it.
        window.simulate_resize(gpui_kit::size(gpui_kit::px(1000.), gpui_kit::px(2400.)));
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        press(window, "update-auto");
        assert_eq!(changes(&queue), [SettingChange::UpdateAuto(false)]);

        // The page keeps showing what the service broadcast: a broadcast moves the controls, and a refusal (the same settings
        // again) puts them back.
        let changed = PortalSettings {
            update_channel: UpdateChannelType::PreRelease,
            update_auto: false,
            update_auto_type: UpdateAutoType::Visible,
            ..update_settings()
        };
        page.update_in(window, |page, window, cx| {
            page.on_setting(
                &changed,
                &SettingChange::UpdateChannel(UpdateChannelType::PreRelease),
                window,
                cx,
            );
        });
        assert_eq!(shown(window, &channel), Some(UpdateChannelType::PreRelease));
        assert_eq!(shown(window, &mode), Some(UpdateAutoType::Visible));
        page.update_in(window, |page, window, cx| {
            page.on_setting(
                &update_settings(),
                &SettingChange::UpdateChannel(UpdateChannelType::PreRelease),
                window,
                cx,
            );
        });
        assert_eq!(shown(window, &channel), Some(UpdateChannelType::Release));

        // While the service is unreachable the switch sends nothing.
        let (_page, window, queue, _copied) = data_page(cx, &update_settings(), false);
        window.simulate_resize(gpui_kit::size(gpui_kit::px(1000.), gpui_kit::px(2400.)));
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        press(window, "update-auto");
        assert!(changes(&queue).is_empty(), "a disabled switch sends nothing");
    }

    #[gpui_kit::test]
    fn other_update_limit_unit_is_the_update_limit_type(cx: &mut gpui_kit::TestAppContext) {
        // The legacy row read the unit from the download unit of the network rule; here the two differ and the row shows its own.
        let mut stored = update_settings();
        stored.performance.download_type = "Kilobyte".to_owned();
        stored.performance.upload_type = "Kilobyte".to_owned();
        let (page, window, queue, _copied) = data_page(cx, &stored, true);
        let unit = page.read_with(window, |page, _| page.update_unit.clone());
        assert_eq!(shown(window, &unit), Some("Gigabyte".to_owned()));
        assert_eq!(
            page.read_with(window, |page, cx| page.update_limit.state.read(cx).value())
                .as_ref(),
            "7"
        );

        // Picking a unit sends it with the value of the field.
        pick(window, &unit, "Megabyte".to_owned());
        assert_eq!(
            changes(&queue),
            [SettingChange::UpdateLimit {
                value: 7,
                unit: "Megabyte".to_owned()
            }]
        );

        // The value is clamped to 0..=99999999 and sent with the stored unit, only when it differs from the stored one.
        let commit = |window: &mut gpui_kit::VisualTestContext, text: &'static str| {
            page.update_in(window, |page, window, cx| {
                page.update_limit
                    .state
                    .update(cx, |state, cx| state.set_value(text, window, cx));
                page.commit_limit(window, cx);
            });
        };
        let limit = |value: u32, unit: &str| SettingChange::UpdateLimit {
            value,
            unit: unit.to_owned(),
        };
        commit(window, "99999999");
        assert_eq!(changes(&queue), [limit(99_999_999, "Gigabyte")]);
        commit(window, "0");
        assert_eq!(changes(&queue), [limit(0, "Gigabyte")], "0 is no limit and is sent");
        commit(window, "7");
        assert!(changes(&queue).is_empty(), "the stored value is not sent again");
        commit(window, "");
        assert!(changes(&queue).is_empty(), "an empty field reverts");
        assert_eq!(
            page.read_with(window, |page, cx| page.update_limit.state.read(cx).value())
                .as_ref(),
            "7"
        );

        // A migrated unit the Portal does not offer is shown as stored, and the value can change in it.
        let terabyte = PortalSettings {
            update_limit_type: "Terabyte".to_owned(),
            ..stored.clone()
        };
        page.update_in(window, |page, window, cx| page.replace_settings(&terabyte, window, cx));
        assert_eq!(shown(window, &unit), Some("Terabyte".to_owned()));
        commit(window, "5");
        assert_eq!(changes(&queue), [limit(5, "Terabyte")]);
        // Choosing one of the three replaces it, and once the service broadcast that the old one is no longer offered.
        // It goes out with the number the field shows, which the service stored in the old unit a moment ago.
        pick(window, &unit, "Kilobyte".to_owned());
        assert_eq!(changes(&queue), [limit(5, "Kilobyte")]);
        let kilobyte = PortalSettings {
            update_limit_value: 5,
            update_limit_type: "Kilobyte".to_owned(),
            ..stored.clone()
        };
        page.update_in(window, |page, window, cx| {
            page.on_setting(&kilobyte, &limit(5, "Kilobyte"), window, cx);
        });
        assert_eq!(shown(window, &unit), Some("Kilobyte".to_owned()));

        // While the service is unreachable the field sends nothing and shows the stored value again.
        let (page, window, queue, _copied) = data_page(cx, &stored, false);
        page.update_in(window, |page, window, cx| {
            page.update_limit
                .state
                .update(cx, |state, cx| state.set_value("9", window, cx));
            page.commit_limit(window, cx);
        });
        assert!(changes(&queue).is_empty());
        assert_eq!(
            page.read_with(window, |page, cx| page.update_limit.state.read(cx).value())
                .as_ref(),
            "7"
        );
    }

    #[gpui_kit::test]
    fn rtl_other_update_group_mirrors(cx: &mut gpui_kit::TestAppContext) {
        for (code, rtl) in [("EN", false), ("DE", false), ("AR", true), ("HE", true)] {
            cx.update(gpui_kit::init);
            cx.update(|cx| {
                let language = Language::from_code(code).expect("one of the 25 languages");
                i18n::apply_language(language, Source::Settings, cx);
            });
            let (link, _queue) = ServiceLink::recording();
            let (page, window) = cx.add_window_view(move |window, cx| OtherPage::new(link, window, cx));
            window.simulate_resize(gpui_kit::size(gpui_kit::px(1000.), gpui_kit::px(2400.)));
            page.update_in(window, |page, window, cx| {
                page.set_connected(true, cx);
                page.load(&update_settings(), window, cx);
            });
            window.run_until_parked();
            window.update(|window, cx| {
                _ = window.draw(cx);
            });
            fn bounds(
                window: &mut gpui_kit::VisualTestContext,
                code: &str,
                name: &'static str,
            ) -> gpui_kit::Bounds<gpui_kit::Pixels> {
                window.debug_bounds(name).unwrap_or_else(|| panic!("{code}: no {name}"))
            }
            // The selects of the rows sit at the end edge: the left half in a right-to-left layout.
            for name in ["update-channel", "update-method", "update-mode"] {
                let select = bounds(window, code, name);
                assert_eq!(select.center().x < gpui_kit::px(500.), rtl, "{code}: {name} {select:?}");
                assert!(
                    select.left() >= gpui_kit::px(0.) && select.right() <= gpui_kit::px(1000.),
                    "{code}: {name}"
                );
            }
            // The number comes first and its unit follows it, from the start edge.
            let (limit, unit) = (
                bounds(window, code, "update-limit"),
                bounds(window, code, "update-unit"),
            );
            if rtl {
                assert!(
                    unit.right() <= limit.left() + gpui_kit::px(0.5),
                    "{code}: {limit:?} {unit:?}"
                );
            } else {
                assert!(
                    limit.right() <= unit.left() + gpui_kit::px(0.5),
                    "{code}: {limit:?} {unit:?}"
                );
            }
        }
    }
}
