//! The Performance page (UI-SPEC "Settings pages", PERF-01, D-26): the performance rules in the legacy order. Every control
//! sends a SettingChange and shows only what the service broadcast; a refused change shows the broadcast value again.
//! The service is the only writer of the rules (D-25) and clamps every value; the page clamps for display only.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    input::{Input, InputEvent},
    select::Select,
    switch::Switch,
};
use gpui_kit::*;
use sucrose_core::settings::{FullScreenAction, FullScreenScope, PauseKind, RuleCondition};
use sucrose_ipc::portal::{PING_HOSTS, PermissionsView, PortalRequest, PortalSettings, STORAGE_UNITS, SettingChange};
use sucrose_platform::SettingsPane;

use super::{
    row::{
        Choice, ChoiceSelect, ControlState, NUMBER_WIDTH, NoteButton, NumberField, SELECT_WIDTH, SettingRow,
        accessibility_line, choice_select, control_state, footer_line, label_text, on_choice, select_box, show_choice,
    },
    wallpaper::info_alert,
};
use crate::{app::AdapterLists, i18n::tr, ipc::ServiceLink, theme::Mirror as _};

/// The width of the popup of an adapter select: wider than the 200 px select, so a long adapter name shows whole there
/// while the closed select cuts it with an ellipsis.
const ADAPTER_MENU_WIDTH: f32 = 420.0;

/// The rule groups under their headings, in the legacy order (the Performance Counters and the Pause Rule come first,
/// under the heading of the page).
pub const GROUPS: [(&str, &[RuleCondition]); 4] = [
    (
        "Portal.Area.SystemResources",
        &[
            RuleCondition::Processor,
            RuleCondition::Graphic,
            RuleCondition::Memory,
            RuleCondition::Network,
        ],
    ),
    (
        "Portal.Area.OperatingSystem",
        &[
            RuleCondition::Lock,
            RuleCondition::Sleep,
            RuleCondition::Console,
            RuleCondition::Session,
            RuleCondition::ScreenSaver,
        ],
    ),
    (
        "Portal.Area.Laptop",
        &[RuleCondition::Battery, RuleCondition::BatterySaver],
    ),
    (
        "Portal.Area.System",
        &[
            RuleCondition::Virtual,
            RuleCondition::Remote,
            RuleCondition::FullScreen,
            RuleCondition::Focus,
        ],
    ),
];

/// Every rule the page shows, in the order of its rows (the groups one after the other).
pub const RULES: [RuleCondition; 15] = [
    RuleCondition::Processor,
    RuleCondition::Graphic,
    RuleCondition::Memory,
    RuleCondition::Network,
    RuleCondition::Lock,
    RuleCondition::Sleep,
    RuleCondition::Console,
    RuleCondition::Session,
    RuleCondition::ScreenSaver,
    RuleCondition::Battery,
    RuleCondition::BatterySaver,
    RuleCondition::Virtual,
    RuleCondition::Remote,
    RuleCondition::FullScreen,
    RuleCondition::Focus,
];

/// The localization keys of a rule's row: its title and its description.
pub fn rule_keys(condition: RuleCondition) -> (&'static str, &'static str) {
    match condition {
        RuleCondition::Processor => (
            "Portal.PerformanceSettingPage.Processor",
            "Portal.PerformanceSettingPage.Processor.Description",
        ),
        RuleCondition::Graphic => (
            "Portal.PerformanceSettingPage.Graphic",
            "Portal.PerformanceSettingPage.Graphic.Description",
        ),
        RuleCondition::Memory => (
            "Portal.PerformanceSettingPage.Memory",
            "Portal.PerformanceSettingPage.Memory.Description",
        ),
        RuleCondition::Network => (
            "Portal.PerformanceSettingPage.Network",
            "Portal.PerformanceSettingPage.Network.Description",
        ),
        RuleCondition::Lock => (
            "Portal.PerformanceSettingPage.Lock",
            "Portal.PerformanceSettingPage.Lock.Description",
        ),
        RuleCondition::Sleep => (
            "Portal.PerformanceSettingPage.Sleep",
            "Portal.PerformanceSettingPage.Sleep.Description",
        ),
        RuleCondition::Console => (
            "Portal.PerformanceSettingPage.Console",
            "Portal.PerformanceSettingPage.Console.Description",
        ),
        RuleCondition::Session => (
            "Portal.PerformanceSettingPage.Session",
            "Portal.PerformanceSettingPage.Session.Description",
        ),
        RuleCondition::ScreenSaver => (
            "Portal.PerformanceSettingPage.ScreenSaver",
            "Portal.PerformanceSettingPage.ScreenSaver.Description",
        ),
        RuleCondition::Battery => (
            "Portal.PerformanceSettingPage.Battery",
            "Portal.PerformanceSettingPage.Battery.Description",
        ),
        RuleCondition::BatterySaver => (
            "Portal.PerformanceSettingPage.BatterySaver",
            "Portal.PerformanceSettingPage.BatterySaver.Description",
        ),
        RuleCondition::Virtual => (
            "Portal.PerformanceSettingPage.Virtual",
            "Portal.PerformanceSettingPage.Virtual.Description",
        ),
        RuleCondition::Remote => (
            "Portal.PerformanceSettingPage.Remote",
            "Portal.PerformanceSettingPage.Remote.Description",
        ),
        RuleCondition::FullScreen => (
            "Portal.PerformanceSettingPage.FullScreen",
            "Portal.PerformanceSettingPage.FullScreen.Description",
        ),
        RuleCondition::Focus => (
            "Portal.PerformanceSettingPage.Focus",
            "Portal.PerformanceSettingPage.Focus.Description",
        ),
    }
}

/// The key of the muted line under the row of `condition` on the OS `os` (the value of `std::env::consts::OS`), where
/// the OS names what the rule follows in words of its own: macOS calls the Battery Saver rule's mode Low Power Mode
/// (D-19), and its Remote Desktop and Virtualization rules follow programs and a Screen Sharing that Windows does not
/// have (D-14).
pub fn rule_hint_key(condition: RuleCondition, os: &str) -> Option<&'static str> {
    if os != "macos" {
        return None;
    }
    match condition {
        RuleCondition::BatterySaver => Some("Portal.PerformanceSettingPage.LowPowerHint"),
        RuleCondition::Remote => Some("Portal.PerformanceSettingPage.RemoteHint"),
        RuleCondition::Virtual => Some("Portal.PerformanceSettingPage.VirtualHint"),
        _ => None,
    }
}

/// The title key of every row of the page, in the order the rows are drawn: the counters, the pause rule, then the rules
/// group by group.
#[cfg(test)]
pub fn row_keys() -> Vec<&'static str> {
    let mut keys = vec![
        "Portal.PerformanceSettingPage.Counter",
        "Portal.PerformanceSettingPage.Pause",
    ];
    for (_, conditions) in GROUPS {
        keys.extend(conditions.iter().map(|condition| rule_keys(*condition).0));
    }
    keys
}

/// What `condition` does according to `settings`; Resume (the legacy default) for a rule the service did not list.
pub fn action_of(settings: &PortalSettings, condition: RuleCondition) -> FullScreenAction {
    settings
        .performance
        .actions
        .iter()
        .find(|(known, _)| *known == condition)
        .map_or_else(FullScreenAction::default, |(_, action)| *action)
}

/// The change that sets what `condition` does.
pub fn action_change(condition: RuleCondition, action: FullScreenAction) -> SettingChange {
    SettingChange::PerformanceAction { condition, action }
}

/// The options of an action select, in the legacy order.
pub fn action_choices() -> Vec<Choice<FullScreenAction>> {
    [
        (FullScreenAction::Close, "Portal.Enum.PerformanceType.Close"),
        (FullScreenAction::Pause, "Portal.Enum.PerformanceType.Pause"),
        (FullScreenAction::Resume, "Portal.Enum.PerformanceType.Resume"),
    ]
    .into_iter()
    .map(|(action, key)| Choice::new(action, tr(key)))
    .collect()
}

/// The options of the Pause Rule select.
pub fn pause_choices() -> Vec<Choice<PauseKind>> {
    [
        (PauseKind::Light, "Portal.Enum.PausePerformanceType.Light"),
        (PauseKind::Heavy, "Portal.Enum.PausePerformanceType.Heavy"),
    ]
    .into_iter()
    .map(|(kind, key)| Choice::new(kind, tr(key)))
    .collect()
}

/// The options of the Affects select of the Full Screen row: only the screen of the application, or every screen.
pub fn scope_choices() -> Vec<Choice<FullScreenScope>> {
    [
        (
            FullScreenScope::AffectedMonitor,
            "Portal.PerformanceSettingPage.FullScreen.Scope.Screen",
        ),
        (
            FullScreenScope::AllMonitors,
            "Portal.PerformanceSettingPage.FullScreen.Scope.All",
        ),
    ]
    .into_iter()
    .map(|(scope, key)| Choice::new(scope, tr(key)))
    .collect()
}

/// Whether the counters note shows: only while the stored counters are off, as the legacy expander showed it. Nothing
/// shows before the settings arrive.
pub fn shows_counter_note(counter: Option<bool>) -> bool {
    counter == Some(false)
}

/// Whether the row of `condition` carries the Affects select: the scope is read for Full Screen only.
pub fn shows_scope(condition: RuleCondition) -> bool {
    condition == RuleCondition::FullScreen
}

/// The options of the unit selects of the upload and download sizes, smallest first.
pub fn unit_choices() -> Vec<Choice<String>> {
    STORAGE_UNITS
        .iter()
        .map(|unit| Choice::new((*unit).to_owned(), tr(&format!("Portal.Enum.StorageType.{unit}"))))
        .collect()
}

/// The options of the host select of the ping value; the hosts are names of services, not words, so they are not
/// translated.
pub fn host_choices() -> Vec<Choice<String>> {
    PING_HOSTS
        .iter()
        .map(|host| Choice::new((*host).to_owned(), SharedString::from(*host)))
        .collect()
}

/// The options of an adapter select: the adapter names whole, or the one legacy empty-list text (`empty_key`) while the
/// machine has none.
pub fn adapter_choices(list: &[String], empty_key: &str) -> Vec<Choice<String>> {
    if list.is_empty() {
        vec![Choice::new(String::new(), tr(empty_key))]
    } else {
        list.iter()
            .map(|name| Choice::new(name.clone(), SharedString::from(name.clone())))
            .collect()
    }
}

/// Whether an adapter select is disabled: it has nothing to choose from.
pub fn adapter_disabled(list: &[String]) -> bool {
    list.is_empty()
}

/// The adapter an adapter select shows: the stored one while the machine still has it, else the one the service
/// measures, else the first; nothing while the list is empty.
pub fn adapter_selected(list: &[String], stored: &str, effective: &str) -> Option<String> {
    [stored, effective]
        .into_iter()
        .find(|name| !name.is_empty() && list.iter().any(|known| known == name))
        .map(str::to_owned)
        .or_else(|| list.first().cloned())
}

/// The battery icon for a charge threshold: empty at zero, then low, medium and full (the legacy icon followed the value
/// in steps of ten).
pub fn battery_icon(value: u8) -> IconName {
    match value {
        0 => IconName::BatteryWarning,
        1..=20 => IconName::BatteryLow,
        21..=60 => IconName::BatteryMedium,
        _ => IconName::BatteryFull,
    }
}

/// The largest size of an upload or download threshold.
const SIZE_MAX: u32 = 99_999_999;

/// The numeric fields of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Processor Usage (%).
    Processor,
    /// Graphics Usage (%).
    Graphic,
    /// Memory Usage (%).
    Memory,
    /// Battery Status (%).
    Battery,
    /// Ping Value (MS).
    Ping,
    /// Upload Size.
    Upload,
    /// Download Size.
    Download,
}

impl Field {
    /// Every field, in the order of `PerformancePage::fields`.
    pub const ALL: [Self; 7] = [
        Self::Processor,
        Self::Graphic,
        Self::Memory,
        Self::Battery,
        Self::Ping,
        Self::Upload,
        Self::Download,
    ];

    fn index(self) -> usize {
        Self::ALL.iter().position(|field| *field == self).unwrap_or_default()
    }

    /// The least and the most value the field takes (the legacy NumberBox ranges).
    pub fn range(self) -> (u32, u32) {
        match self {
            Self::Processor | Self::Graphic | Self::Memory | Self::Battery => (0, 100),
            Self::Ping => (0, 1000),
            Self::Upload | Self::Download => (0, SIZE_MAX),
        }
    }

    /// The value the service reported for this field.
    pub fn value(self, settings: &PortalSettings) -> u32 {
        let view = &settings.performance;
        match self {
            Self::Processor => u32::from(view.processor_usage),
            Self::Graphic => u32::from(view.graphic_usage),
            Self::Memory => u32::from(view.memory_usage),
            Self::Battery => u32::from(view.battery_usage),
            Self::Ping => u32::from(view.ping_value),
            Self::Upload => view.upload_value,
            Self::Download => view.download_value,
        }
    }

    /// The change that sets this field to `value`; a value past the range of the key is cut to its largest.
    pub fn change(self, value: u32) -> SettingChange {
        let percent = || u8::try_from(value.min(100)).unwrap_or(100);
        match self {
            Self::Processor => SettingChange::ProcessorUsage(percent()),
            Self::Graphic => SettingChange::GraphicUsage(percent()),
            Self::Memory => SettingChange::MemoryUsage(percent()),
            Self::Battery => SettingChange::BatteryUsage(percent()),
            Self::Ping => SettingChange::PingValue(u16::try_from(value.min(1000)).unwrap_or(1000)),
            Self::Upload => SettingChange::UploadValue(value.min(SIZE_MAX)),
            Self::Download => SettingChange::DownloadValue(value.min(SIZE_MAX)),
        }
    }

    /// The field a change belongs to, if it belongs to one.
    pub fn of(change: &SettingChange) -> Option<Self> {
        match change {
            SettingChange::ProcessorUsage(_) => Some(Self::Processor),
            SettingChange::GraphicUsage(_) => Some(Self::Graphic),
            SettingChange::MemoryUsage(_) => Some(Self::Memory),
            SettingChange::BatteryUsage(_) => Some(Self::Battery),
            SettingChange::PingValue(_) => Some(Self::Ping),
            SettingChange::UploadValue(_) => Some(Self::Upload),
            SettingChange::DownloadValue(_) => Some(Self::Download),
            _ => None,
        }
    }
}

impl EventEmitter<NoteButton> for PerformancePage {}

/// The Performance settings page.
pub struct PerformancePage {
    link: ServiceLink,
    settings: Option<PortalSettings>,
    connected: bool,
    /// The adapters the service listed last (empty until it answers).
    adapters: AdapterLists,
    /// The Pause Rule select.
    pause: ChoiceSelect<PauseKind>,
    /// The action select of each rule, in the order of [`RULES`].
    actions: Vec<(RuleCondition, ChoiceSelect<FullScreenAction>)>,
    /// The Affects select of the Full Screen row.
    scope: ChoiceSelect<FullScreenScope>,
    /// The graphics adapter select.
    graphic_adapter: ChoiceSelect<String>,
    /// The network adapter select.
    network_adapter: ChoiceSelect<String>,
    /// The unit select of the upload size.
    upload_unit: ChoiceSelect<String>,
    /// The unit select of the download size.
    download_unit: ChoiceSelect<String>,
    /// The host select of the ping value.
    ping_host: ChoiceSelect<String>,
    /// The numeric fields, in the order of [`Field::ALL`].
    fields: [NumberField; 7],
    /// The OS the page is drawn for, a value of `std::env::consts::OS`: which lines under a rule it shows.
    os: &'static str,
    /// What the service told the OS has not allowed (06-69); the note of the Focus Mode row follows it.
    permissions: PermissionsView,
    _subscriptions: Vec<Subscription>,
}

const GRAPHIC_EMPTY: &str = "Portal.PerformanceSettingPage.Graphic.GraphicAdapter.Empty";
const NETWORK_EMPTY: &str = "Portal.PerformanceSettingPage.Network.NetworkAdapter.Empty";

impl PerformancePage {
    /// A page that shows skeletons until the service reports the settings.
    pub fn new(link: ServiceLink, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pause = choice_select(pause_choices(), None, window, cx);
        let scope = choice_select(scope_choices(), None, window, cx);
        let graphic_adapter = choice_select(adapter_choices(&[], GRAPHIC_EMPTY), None, window, cx);
        let network_adapter = choice_select(adapter_choices(&[], NETWORK_EMPTY), None, window, cx);
        let upload_unit = choice_select(unit_choices(), None, window, cx);
        let download_unit = choice_select(unit_choices(), None, window, cx);
        let ping_host = choice_select(host_choices(), None, window, cx);
        let mut subscriptions = vec![
            on_choice(&pause, window, cx, |this, kind, _, _| {
                this.send(SettingChange::PausePerformanceType(kind));
            }),
            on_choice(&scope, window, cx, |this, scope, _, _| {
                this.send(SettingChange::FullScreenScope(scope));
            }),
            on_choice(&graphic_adapter, window, cx, |this, name, _, _| {
                this.send(SettingChange::GraphicAdapter(name));
            }),
            on_choice(&network_adapter, window, cx, |this, name, _, _| {
                this.send(SettingChange::NetworkAdapter(name));
            }),
            on_choice(&upload_unit, window, cx, |this, unit, _, _| {
                this.send(SettingChange::UploadType(unit));
            }),
            on_choice(&download_unit, window, cx, |this, unit, _, _| {
                this.send(SettingChange::DownloadType(unit));
            }),
            on_choice(&ping_host, window, cx, |this, host, _, _| {
                this.send(SettingChange::PingType(host));
            }),
        ];
        let mut actions = Vec::new();
        for condition in RULES {
            let select = choice_select(action_choices(), None, window, cx);
            subscriptions.push(on_choice(&select, window, cx, move |this, action, _, _| {
                this.send(action_change(condition, action));
            }));
            actions.push((condition, select));
        }
        let fields = Field::ALL.map(|field| {
            let (min, max) = field.range();
            NumberField::new(min, max, window, cx)
        });
        // Enter and leaving the field commit what was typed (UI-SPEC: not per keystroke).
        for field in Field::ALL {
            subscriptions.push(cx.subscribe_in(
                &fields[field.index()].state,
                window,
                move |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        this.commit(field, window, cx);
                    }
                },
            ));
        }
        Self {
            link,
            settings: None,
            connected: false,
            adapters: AdapterLists::default(),
            pause,
            actions,
            scope,
            graphic_adapter,
            network_adapter,
            upload_unit,
            download_unit,
            ping_host,
            fields,
            os: std::env::consts::OS,
            permissions: PermissionsView::default(),
            _subscriptions: subscriptions,
        }
    }

    /// Whether the service is connected.
    pub fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
        if self.connected != connected {
            self.connected = connected;
            cx.notify();
        }
    }

    /// What the service told the OS has not allowed; the note of the Focus Mode row follows it.
    pub fn set_permissions(&mut self, view: &PermissionsView, cx: &mut Context<Self>) {
        if self.permissions != *view {
            self.permissions = view.clone();
            cx.notify();
        }
    }

    /// The page as it is on the OS `os`, whatever machine the test runs on.
    #[cfg(test)]
    pub(crate) fn as_on(&mut self, os: &'static str) {
        self.os = os;
    }

    /// The service reported every setting (Welcome): every control shows its value.
    pub fn load(&mut self, settings: &PortalSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.settings = Some(settings.clone());
        let view = &settings.performance;
        show_choice(&self.pause, &view.pause, window, cx);
        show_choice(&self.scope, &view.scope, window, cx);
        for (condition, select) in &self.actions {
            show_choice(select, &action_of(settings, *condition), window, cx);
        }
        show_choice(&self.upload_unit, &view.upload_type, window, cx);
        show_choice(&self.download_unit, &view.download_type, window, cx);
        show_choice(&self.ping_host, &view.ping_type, window, cx);
        for field in Field::ALL {
            self.fields[field.index()].show(field.value(settings), window, cx);
        }
        self.show_adapters(true, window, cx);
        cx.notify();
    }

    /// The service listed the adapters of the machine: both adapter selects offer them and show the one measured.
    pub fn set_adapters(&mut self, adapters: &AdapterLists, window: &mut Window, cx: &mut Context<Self>) {
        self.adapters = adapters.clone();
        self.show_adapters(true, window, cx);
        cx.notify();
    }

    /// The language changed: every select holds its options in the new language again, with the same value chosen. The
    /// adapter lists carry the translated empty text, so they are built again too. The hosts of the ping select are
    /// names, not words, and stay.
    pub fn rebuild_labels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        super::row::set_choices(&self.pause, pause_choices(), window, cx);
        super::row::set_choices(&self.scope, scope_choices(), window, cx);
        for (_, select) in &self.actions {
            super::row::set_choices(select, action_choices(), window, cx);
        }
        super::row::set_choices(&self.upload_unit, unit_choices(), window, cx);
        super::row::set_choices(&self.download_unit, unit_choices(), window, cx);
        self.show_adapters(true, window, cx);
        cx.notify();
    }

    /// The values the selects show now, for the live switch test.
    #[cfg(test)]
    pub fn selection_snapshot(&self, cx: &App) -> Vec<String> {
        let mut shown = vec![
            format!("{:?}", self.pause.read(cx).selected_value()),
            format!("{:?}", self.scope.read(cx).selected_value()),
        ];
        shown.extend(
            self.actions
                .iter()
                .map(|(_, select)| format!("{:?}", select.read(cx).selected_value())),
        );
        shown.push(format!("{:?}", self.upload_unit.read(cx).selected_value()));
        shown.push(format!("{:?}", self.download_unit.read(cx).selected_value()));
        shown
    }

    /// Shows the adapter selections, with their lists when `items` is set.
    fn show_adapters(&self, items: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (graphic, network) = self.settings.as_ref().map_or(("", ""), |settings| {
            (
                settings.performance.graphic_adapter.as_str(),
                settings.performance.network_adapter.as_str(),
            )
        });
        for (select, list, stored, effective, empty) in [
            (
                &self.graphic_adapter,
                &self.adapters.graphics,
                graphic,
                self.adapters.graphic_selected.as_str(),
                GRAPHIC_EMPTY,
            ),
            (
                &self.network_adapter,
                &self.adapters.network,
                network,
                self.adapters.network_selected.as_str(),
                NETWORK_EMPTY,
            ),
        ] {
            if items {
                super::row::set_choices(select, adapter_choices(list, empty), window, cx);
            }
            let shown = adapter_selected(list, stored, effective).unwrap_or_default();
            show_choice(select, &shown, window, cx);
        }
    }

    /// A setting changed or its change was refused: `settings` holds the broadcast values, and the control of `change`
    /// shows its broadcast value again.
    pub fn on_setting(
        &mut self,
        settings: &PortalSettings,
        change: &SettingChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings = Some(settings.clone());
        let view = &settings.performance;
        match change {
            SettingChange::PausePerformanceType(_) => show_choice(&self.pause, &view.pause, window, cx),
            SettingChange::FullScreenScope(_) => show_choice(&self.scope, &view.scope, window, cx),
            SettingChange::PerformanceAction { condition, .. } => {
                if let Some((_, select)) = self.actions.iter().find(|(known, _)| known == condition) {
                    show_choice(select, &action_of(settings, *condition), window, cx);
                }
            }
            SettingChange::UploadType(_) => show_choice(&self.upload_unit, &view.upload_type, window, cx),
            SettingChange::DownloadType(_) => show_choice(&self.download_unit, &view.download_type, window, cx),
            SettingChange::PingType(_) => show_choice(&self.ping_host, &view.ping_type, window, cx),
            SettingChange::GraphicAdapter(_) | SettingChange::NetworkAdapter(_) => {
                self.show_adapters(false, window, cx);
            }
            other => {
                if let Some(field) = Field::of(other) {
                    self.fields[field.index()].show(field.value(settings), window, cx);
                }
            }
        }
        cx.notify();
    }

    /// Whether the cursor is in a field or select of this page (Escape then belongs to it).
    pub fn field_focused(&self, window: &Window, cx: &App) -> bool {
        fn inside<T: Clone + PartialEq + 'static>(select: &ChoiceSelect<T>, window: &Window, cx: &App) -> bool {
            select.read(cx).focus_handle(cx).contains_focused(window, cx)
        }
        self.fields.iter().any(|field| field.focused(window, cx))
            || inside(&self.pause, window, cx)
            || inside(&self.scope, window, cx)
            || inside(&self.graphic_adapter, window, cx)
            || inside(&self.network_adapter, window, cx)
            || inside(&self.upload_unit, window, cx)
            || inside(&self.download_unit, window, cx)
            || inside(&self.ping_host, window, cx)
            || self.actions.iter().any(|(_, select)| inside(select, window, cx))
    }

    fn state(&self) -> ControlState {
        control_state(self.settings.is_some(), self.connected)
    }

    /// Sends `change`; the controls keep showing the broadcast value until the service answers.
    fn send(&self, change: SettingChange) {
        if self.state() == ControlState::Enabled {
            self.link.send(PortalRequest::Change(change));
        }
    }

    /// Commits a numeric field: the clamped value is shown and sent when it differs from the broadcast one.
    fn commit(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else { return };
        let previous = field.value(settings);
        let input = &self.fields[field.index()];
        if self.state() != ControlState::Enabled {
            input.show(previous, window, cx);
            return;
        }
        if let Some(value) = input.commit(previous, window, cx) {
            self.link.send(PortalRequest::Change(field.change(value)));
        }
    }

    fn number_input(&self, field: Field) -> AnyElement {
        div()
            .w(px(NUMBER_WIDTH))
            .child(Input::new(&self.fields[field.index()].state).disabled(self.state().disabled()))
            .into_any_element()
    }

    /// A footer line with a percentage field.
    fn usage_line(&self, label_key: &str, field: Field) -> AnyElement {
        footer_line(label_text(label_key), self.number_input(field))
    }

    /// A footer line with a size or ping field and the select of its unit or host beside it.
    fn sized_line(&self, label_key: &str, field: Field, select: &ChoiceSelect<String>) -> AnyElement {
        footer_line(
            label_text(label_key),
            crate::theme::row()
                .gap_2()
                .child(self.number_input(field))
                .child(select_box(select, self.state().disabled())),
        )
    }

    /// A footer line with an adapter select, disabled while the list is empty.
    fn adapter_line(&self, label_key: &str, select: &ChoiceSelect<String>, list: &[String]) -> AnyElement {
        let disabled = self.state().disabled() || adapter_disabled(list);
        footer_line(
            label_text(label_key),
            div().w(px(SELECT_WIDTH)).flex_shrink_0().child(
                Select::new(select)
                    .menu_width(px(ADAPTER_MENU_WIDTH))
                    .disabled(disabled),
            ),
        )
    }

    /// The footer of a rule's row: its sub-fields, whatever the action is (they stay editable).
    fn rule_footer(&self, condition: RuleCondition, cx: &App) -> Vec<AnyElement> {
        match condition {
            RuleCondition::Processor => vec![self.usage_line(
                "Portal.PerformanceSettingPage.Processor.ProcessorUsage",
                Field::Processor,
            )],
            RuleCondition::Graphic => vec![
                self.adapter_line(
                    "Portal.PerformanceSettingPage.Graphic.GraphicAdapter",
                    &self.graphic_adapter,
                    &self.adapters.graphics,
                ),
                self.usage_line("Portal.PerformanceSettingPage.Graphic.GraphicUsage", Field::Graphic),
            ],
            RuleCondition::Memory => {
                vec![self.usage_line("Portal.PerformanceSettingPage.Memory.MemoryUsage", Field::Memory)]
            }
            RuleCondition::Network => vec![
                self.adapter_line(
                    "Portal.PerformanceSettingPage.Network.NetworkAdapter",
                    &self.network_adapter,
                    &self.adapters.network,
                ),
                self.sized_line(
                    "Portal.PerformanceSettingPage.Network.NetworkUpload",
                    Field::Upload,
                    &self.upload_unit,
                ),
                self.sized_line(
                    "Portal.PerformanceSettingPage.Network.NetworkDownload",
                    Field::Download,
                    &self.download_unit,
                ),
                self.sized_line(
                    "Portal.PerformanceSettingPage.Network.NetworkPing",
                    Field::Ping,
                    &self.ping_host,
                ),
            ],
            RuleCondition::Battery => {
                let charge = self.settings.as_ref().map_or(0, |settings| {
                    u8::try_from(Field::Battery.value(settings)).unwrap_or(100)
                });
                vec![footer_line(
                    label_text("Portal.PerformanceSettingPage.Battery.BatteryUsage"),
                    crate::theme::row()
                        .gap_2()
                        .items_center()
                        .child(
                            Icon::new(battery_icon(charge))
                                .with_size(px(20.))
                                .text_color(cx.theme().muted_foreground),
                        )
                        .child(self.number_input(Field::Battery)),
                )]
            }
            condition if shows_scope(condition) => vec![
                footer_line(
                    label_text("Portal.PerformanceSettingPage.FullScreen.Scope"),
                    select_box(&self.scope, self.state().disabled()),
                ),
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr("Portal.PerformanceSettingPage.FullScreen.Scope.Description"))
                    .into_any_element(),
            ],
            _ => Vec::new(),
        }
    }

    /// The action select of `condition`.
    fn action_select(&self, condition: RuleCondition) -> Option<&ChoiceSelect<FullScreenAction>> {
        self.actions
            .iter()
            .find(|(known, _)| *known == condition)
            .map(|(_, select)| select)
    }

    /// The row of a rule: its title and description over the action select, then its footer lines.
    fn rule_row(&self, condition: RuleCondition, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (title, description) = rule_keys(condition);
        let state = self.state();
        let mut row = SettingRow::new(tr(title), Some(tr(description))).state(state);
        if let Some(select) = self.action_select(condition) {
            row = row.control(select_box(select, state.disabled()), SELECT_WIDTH);
        }
        for line in self.rule_footer(condition, cx) {
            row = row.footer(line);
        }
        if condition == RuleCondition::Focus && self.os == "macos" {
            // The rule that asks whether the desktop has the focus carries the offer about Accessibility (D-13).
            let grant = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(NoteButton(SettingsPane::Accessibility)));
            let causes = &self.permissions.causes;
            if let Some(line) =
                accessibility_line("performance-accessibility-note", causes, Box::new(grant), window, cx)
            {
                row = row.footer(line);
            }
        }
        if let Some(key) = rule_hint_key(condition, self.os) {
            row = row.footer(
                div()
                    .text_start()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(key)),
            );
        }
        row.build(cx)
    }

    /// The Performance Counters row: the switch and the note that no rule works while it is off.
    fn counter_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state();
        let counter = self.settings.as_ref().map(|settings| settings.performance.counter);
        let on = counter.unwrap_or(false);
        let switch = Switch::new("performance-counter")
            .checked(on)
            .disabled(state.disabled())
            .accessibility_label(tr("Portal.PerformanceSettingPage.Counter"))
            .on_click(cx.listener(|this, value: &bool, _, _| this.send(SettingChange::PerformanceCounter(*value))));
        let mut row = SettingRow::new(
            tr("Portal.PerformanceSettingPage.Counter"),
            Some(tr("Portal.PerformanceSettingPage.Counter.Description")),
        )
        .control(switch, 40.)
        .state(state);
        if shows_counter_note(counter) {
            row = row.footer(info_alert(tr("Portal.PerformanceSettingPage.Counter.CounterHint"), cx));
        }
        row.build(cx)
    }

    /// The Pause Rule row: the select and the sentence that says what Light and Heavy do.
    fn pause_row(&self, cx: &App) -> AnyElement {
        let state = self.state();
        SettingRow::new(
            tr("Portal.PerformanceSettingPage.Pause"),
            Some(tr("Portal.PerformanceSettingPage.Pause.Description")),
        )
        .control(select_box(&self.pause, state.disabled()), SELECT_WIDTH)
        .footer(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(tr("Portal.PerformanceSettingPage.Pause.Hint")),
        )
        .state(state)
        .build(cx)
    }
}

impl Render for PerformancePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut groups = vec![super::group(
            tr("Portal.MainWindow.MenuPerformance"),
            vec![self.counter_row(cx), self.pause_row(cx)],
        )];
        for (title, conditions) in GROUPS {
            let rows = conditions
                .iter()
                .map(|condition| self.rule_row(*condition, window, cx))
                .collect();
            groups.push(super::group(tr(title), rows));
        }
        super::column("settings-performance", groups)
    }
}

/// The legacy keys of the rows this page shows, in the order of its rows (`rows::SETTING_ROWS` is checked against it).
#[cfg(test)]
pub const KEYS: &[&str] = &[
    "Portal.PerformanceSettingPage.Counter",
    "Portal.PerformanceSettingPage.Pause",
    "Portal.PerformanceSettingPage.Processor",
    "Portal.PerformanceSettingPage.Processor.ProcessorUsage",
    "Portal.PerformanceSettingPage.Graphic",
    "Portal.PerformanceSettingPage.Graphic.GraphicAdapter",
    "Portal.PerformanceSettingPage.Graphic.GraphicUsage",
    "Portal.PerformanceSettingPage.Memory",
    "Portal.PerformanceSettingPage.Memory.MemoryUsage",
    "Portal.PerformanceSettingPage.Network",
    "Portal.PerformanceSettingPage.Network.NetworkAdapter",
    "Portal.PerformanceSettingPage.Network.NetworkUpload",
    "Portal.PerformanceSettingPage.Network.NetworkDownload",
    "Portal.PerformanceSettingPage.Network.NetworkPing",
    "Portal.PerformanceSettingPage.Lock",
    "Portal.PerformanceSettingPage.Sleep",
    "Portal.PerformanceSettingPage.Console",
    "Portal.PerformanceSettingPage.Session",
    "Portal.PerformanceSettingPage.ScreenSaver",
    "Portal.PerformanceSettingPage.Battery",
    "Portal.PerformanceSettingPage.Battery.BatteryUsage",
    "Portal.PerformanceSettingPage.BatterySaver",
    "Portal.PerformanceSettingPage.Virtual",
    "Portal.PerformanceSettingPage.Remote",
    "Portal.PerformanceSettingPage.FullScreen",
    "Portal.PerformanceSettingPage.FullScreen.Scope",
    "Portal.PerformanceSettingPage.Focus",
];

#[cfg(test)]
mod tests {
    use sucrose_core::settings::{FullScreenAction, FullScreenScope, PauseKind, RuleCondition};
    use sucrose_ipc::portal::{PortalRequest, PortalSettings, SettingChange};

    use super::{RULES, action_change, action_choices, action_of, pause_choices, rule_hint_key, rule_keys};
    use crate::i18n::tr;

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
    fn the_battery_saver_hint_names_low_power_mode_on_macos_only() {
        let key = rule_hint_key(RuleCondition::BatterySaver, "macos").expect("the row has its line");
        assert_eq!(&*tr(key), "On macOS this follows Low Power Mode.");
        for os in ["windows", "linux"] {
            assert_eq!(rule_hint_key(RuleCondition::BatterySaver, os), None, "{os}");
        }
        // Besides this row, only those of the two rules that follow lists and Screen Sharing have a line.
        let lined = [
            RuleCondition::BatterySaver,
            RuleCondition::Remote,
            RuleCondition::Virtual,
        ];
        for rule in RULES {
            assert_eq!(
                rule_hint_key(rule, "macos").is_some(),
                lined.contains(&rule),
                "{rule:?}"
            );
        }
    }

    #[test]
    fn the_remote_and_virtual_rows_say_what_they_cover_on_macos_only() {
        for (rule, text) in [
            (
                RuleCondition::Remote,
                "On macOS this also covers remote tools such as AnyDesk, TeamViewer, RustDesk and VNC viewers, and \
                 macOS Screen Sharing.",
            ),
            (
                RuleCondition::Virtual,
                "On macOS this also covers virtual machine apps such as Parallels, VMware Fusion, UTM and VirtualBox.",
            ),
        ] {
            let key = rule_hint_key(rule, "macos").expect("the row has its line");
            assert_eq!(&*tr(key), text);
            for os in ["windows", "linux"] {
                assert_eq!(rule_hint_key(rule, os), None, "{os}");
            }
        }
        assert_eq!(
            rule_hint_key(RuleCondition::BatterySaver, "macos"),
            Some("Portal.PerformanceSettingPage.LowPowerHint")
        );
    }

    #[test]
    fn performance_a_choice_on_the_processor_row_sends_that_rule_and_that_action() {
        assert_eq!(
            action_change(RuleCondition::Processor, FullScreenAction::Pause),
            SettingChange::PerformanceAction {
                condition: RuleCondition::Processor,
                action: FullScreenAction::Pause
            }
        );
        // The request the page sends is the plain change, never a value it computed from what it shows.
        let request = PortalRequest::Change(action_change(RuleCondition::Processor, FullScreenAction::Close));
        assert!(matches!(
            request,
            PortalRequest::Change(SettingChange::PerformanceAction {
                condition: RuleCondition::Processor,
                action: FullScreenAction::Close
            })
        ));
    }

    #[test]
    fn performance_a_rule_the_service_did_not_list_shows_resume_and_a_listed_one_its_action() {
        let mut shown = settings();
        assert_eq!(action_of(&shown, RuleCondition::Processor), FullScreenAction::Resume);
        shown
            .performance
            .apply(&action_change(RuleCondition::Processor, FullScreenAction::Close));
        assert_eq!(action_of(&shown, RuleCondition::Processor), FullScreenAction::Close);
        assert_eq!(action_of(&shown, RuleCondition::Memory), FullScreenAction::Resume);
    }

    #[test]
    fn performance_the_action_select_offers_close_pause_resume_and_the_pause_rule_light_then_heavy() {
        let actions: Vec<FullScreenAction> = action_choices().iter().map(|choice| choice.value).collect();
        assert_eq!(
            actions,
            [
                FullScreenAction::Close,
                FullScreenAction::Pause,
                FullScreenAction::Resume
            ]
        );
        let kinds: Vec<PauseKind> = pause_choices().iter().map(|choice| choice.value).collect();
        assert_eq!(kinds, [PauseKind::Light, PauseKind::Heavy]);
        let titles: Vec<String> = action_choices().iter().map(|choice| choice.title.to_string()).collect();
        assert_eq!(titles, ["Close", "Pause", "Resume"]);
    }

    #[test]
    fn performance_the_processor_field_follows_the_broadcast_value_within_zero_to_a_hundred() {
        use super::Field;
        let mut shown = settings();
        shown.performance.apply(&SettingChange::ProcessorUsage(70));
        assert_eq!(Field::Processor.value(&shown), 70);
        assert_eq!(Field::Processor.range(), (0, 100));
        assert_eq!(Field::Processor.change(55), SettingChange::ProcessorUsage(55));
        assert_eq!(Field::of(&SettingChange::ProcessorUsage(1)), Some(Field::Processor));
        assert_eq!(Field::of(&SettingChange::PerformanceCounter(true)), None);
    }

    #[test]
    fn performance_the_first_rule_is_the_processor_with_its_legacy_keys() {
        assert_eq!(RULES[0], RuleCondition::Processor);
        let (title, description) = rule_keys(RuleCondition::Processor);
        assert_eq!(&*crate::i18n::tr(title), "Processor Usage");
        assert!(crate::i18n::tr(description).starts_with("What happens to the wallpaper"));
    }

    #[test]
    fn performance_the_counter_hint_and_the_pause_hint_are_the_phase_4_wording() {
        assert_eq!(
            &*crate::i18n::tr("Portal.PerformanceSettingPage.Counter.CounterHint"),
            "Note: None of the performance rules below will work."
        );
        assert!(crate::i18n::tr("Portal.PerformanceSettingPage.Pause.Hint").starts_with("Light pauses playback"));
    }

    #[test]
    fn performance_the_counter_note_shows_only_while_the_counters_are_off() {
        assert!(super::shows_counter_note(Some(false)));
        assert!(!super::shows_counter_note(Some(true)));
        assert!(!super::shows_counter_note(None));
    }

    #[test]
    fn performance_rows_follow_the_legacy_order_in_their_groups() {
        assert_eq!(
            super::row_keys(),
            [
                "Portal.PerformanceSettingPage.Counter",
                "Portal.PerformanceSettingPage.Pause",
                "Portal.PerformanceSettingPage.Processor",
                "Portal.PerformanceSettingPage.Graphic",
                "Portal.PerformanceSettingPage.Memory",
                "Portal.PerformanceSettingPage.Network",
                "Portal.PerformanceSettingPage.Lock",
                "Portal.PerformanceSettingPage.Sleep",
                "Portal.PerformanceSettingPage.Console",
                "Portal.PerformanceSettingPage.Session",
                "Portal.PerformanceSettingPage.ScreenSaver",
                "Portal.PerformanceSettingPage.Battery",
                "Portal.PerformanceSettingPage.BatterySaver",
                "Portal.PerformanceSettingPage.Virtual",
                "Portal.PerformanceSettingPage.Remote",
                "Portal.PerformanceSettingPage.FullScreen",
                "Portal.PerformanceSettingPage.Focus",
            ]
        );
        assert_eq!(
            super::GROUPS.map(|(title, _)| title),
            [
                "Portal.Area.SystemResources",
                "Portal.Area.OperatingSystem",
                "Portal.Area.Laptop",
                "Portal.Area.System"
            ]
        );
        // The rewrite has no communication type (D-26): no row, no key.
        assert!(super::row_keys().iter().all(|key| !key.contains("Communication")));
        assert_eq!(RULES.len(), 15);
    }

    #[test]
    fn performance_every_rule_has_a_title_and_a_description_text() {
        for condition in RULES {
            let (title, description) = rule_keys(condition);
            assert_ne!(&*crate::i18n::tr(title), title, "{condition:?}");
            assert_ne!(&*crate::i18n::tr(description), description, "{condition:?}");
            assert!(title.contains(&format!("{condition:?}")), "{title} names {condition:?}");
        }
    }

    #[test]
    fn performance_sizes_take_zero_to_99999999_ping_zero_to_1000_and_usages_zero_to_100() {
        use super::Field;
        assert_eq!(Field::Upload.range(), (0, 99_999_999));
        assert_eq!(Field::Download.range(), (0, 99_999_999));
        assert_eq!(Field::Ping.range(), (0, 1000));
        for field in [Field::Processor, Field::Graphic, Field::Memory, Field::Battery] {
            assert_eq!(field.range(), (0, 100), "{field:?}");
        }
        assert_eq!(Field::Upload.change(800), SettingChange::UploadValue(800));
        assert_eq!(Field::Download.change(10), SettingChange::DownloadValue(10));
        assert_eq!(Field::Ping.change(321), SettingChange::PingValue(321));
        assert_eq!(Field::Battery.change(50), SettingChange::BatteryUsage(50));
        assert_eq!(Field::Graphic.change(70), SettingChange::GraphicUsage(70));
        assert_eq!(Field::Memory.change(80), SettingChange::MemoryUsage(80));
        // A value past the range of a small key is cut, never wrapped.
        assert_eq!(Field::Ping.change(70_000), SettingChange::PingValue(1000));
        assert_eq!(Field::Memory.change(900), SettingChange::MemoryUsage(100));
        for field in Field::ALL {
            assert_eq!(Field::of(&field.change(1)), Some(field));
        }
    }

    #[test]
    fn performance_the_units_the_hosts_and_the_scope_come_from_the_service_lists() {
        let units: Vec<String> = super::unit_choices().iter().map(|c| c.title.to_string()).collect();
        assert_eq!(
            units,
            [
                "Bit",
                "Byte",
                "Kilobyte",
                "Megabyte",
                "Gigabyte",
                "Terabyte",
                "Petabyte",
                "Exabyte",
                "Zetabyte",
                "Yottabyte"
            ]
        );
        let hosts: Vec<String> = super::host_choices().iter().map(|c| c.value.clone()).collect();
        assert_eq!(hosts, sucrose_ipc::portal::PING_HOSTS);
        let scopes: Vec<(FullScreenScope, String)> = super::scope_choices()
            .iter()
            .map(|c| (c.value, c.title.to_string()))
            .collect();
        assert_eq!(
            scopes,
            [
                (FullScreenScope::AffectedMonitor, "Only that screen".to_owned()),
                (FullScreenScope::AllMonitors, "All screens".to_owned())
            ]
        );
        // The Affects select belongs to the Full Screen row alone.
        for condition in RULES {
            assert_eq!(super::shows_scope(condition), condition == RuleCondition::FullScreen);
        }
    }

    #[test]
    fn performance_an_empty_adapter_list_shows_the_legacy_empty_text_in_a_disabled_select() {
        let empty = super::adapter_choices(&[], "Portal.PerformanceSettingPage.Graphic.GraphicAdapter.Empty");
        assert_eq!(empty.len(), 1);
        assert_eq!(
            &*empty[0].title,
            "The graphic processing units list has not been created yet"
        );
        assert!(super::adapter_disabled(&[]));
        assert!(!super::adapter_disabled(&["A".to_owned()]));
        let network = super::adapter_choices(&[], "Portal.PerformanceSettingPage.Network.NetworkAdapter.Empty");
        assert_eq!(&*network[0].title, "The network adapters list has not been created yet");
    }

    #[test]
    fn performance_the_adapter_shown_is_the_stored_one_then_the_services_choice_then_the_first() {
        let list = ["Adapter A".to_owned(), "Adapter B".to_owned()];
        assert_eq!(
            super::adapter_selected(&list, "Adapter B", "Adapter A"),
            Some("Adapter B".to_owned())
        );
        assert_eq!(
            super::adapter_selected(&list, "", "Adapter B"),
            Some("Adapter B".to_owned())
        );
        assert_eq!(
            super::adapter_selected(&list, "Gone", "Adapter B"),
            Some("Adapter B".to_owned())
        );
        assert_eq!(super::adapter_selected(&list, "", ""), Some("Adapter A".to_owned()));
        assert_eq!(super::adapter_selected(&[], "Adapter A", "Adapter A"), None);
    }

    #[test]
    fn performance_long_adapter_names_stay_whole_in_the_choices() {
        let long =
            "Intel(R) Wi-Fi 6 AX201 160MHz Wireless Network Adapter With A Very Long Descriptive Name".to_owned();
        let choices = super::adapter_choices(std::slice::from_ref(&long), "x");
        assert_eq!(&*choices[0].title, long.as_str());
    }

    #[test]
    fn performance_the_battery_icon_follows_the_value() {
        use gpui_kit::assets::IconName;
        assert_eq!(super::battery_icon(0), IconName::BatteryWarning);
        assert_eq!(super::battery_icon(1), IconName::BatteryLow);
        assert_eq!(super::battery_icon(20), IconName::BatteryLow);
        assert_eq!(super::battery_icon(21), IconName::BatteryMedium);
        assert_eq!(super::battery_icon(60), IconName::BatteryMedium);
        assert_eq!(super::battery_icon(61), IconName::BatteryFull);
        assert_eq!(super::battery_icon(100), IconName::BatteryFull);
    }
}

/// The note of the Focus Mode row on a Mac (06-69). The page is put on an OS with `as_on`.
#[cfg(test)]
mod note_tests {
    use std::{cell::RefCell, rc::Rc};

    use gpui_kit::{AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
    use sucrose_ipc::portal::{PermissionCause, PermissionsView, PortalRequest, PortalSettings};
    use sucrose_platform::SettingsPane;

    use super::PerformancePage;
    use crate::{ipc::ServiceLink, settings::row::NoteButton};

    fn draw(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        window.run_until_parked();
    }

    #[gpui_kit::test]
    fn the_offer_and_the_granted_line_never_show_together_on_performance(cx: &mut TestAppContext) {
        use PermissionCause::{AccessibilityGranted, AccessibilityMissing};
        const OFFER: &str = "performance-accessibility-note";
        const GRANTED: &str = "permission-granted";

        cx.update(gpui_kit::init);
        cx.update(crate::theme::install);
        let (link, queue) = ServiceLink::recording();
        let slot: Rc<RefCell<Option<Entity<PerformancePage>>>> = Rc::default();
        let handed = slot.clone();
        let (_, window) = cx.add_window_view(move |window, cx| {
            let page = cx.new(|cx| PerformancePage::new(link, window, cx));
            *handed.borrow_mut() = Some(page.clone());
            gpui_kit::base::Root::new(page, window, cx)
        });
        let page = slot.borrow().clone().expect("the page was built with the window");
        page.update_in(window, |page, window, cx| {
            page.as_on("macos");
            page.set_connected(true, cx);
            page.load(&PortalSettings::default(), window, cx);
        });
        window.simulate_resize(size(px(1200.), px(4000.)));
        let pressed: Rc<RefCell<Vec<NoteButton>>> = Rc::default();
        let seen = pressed.clone();
        window.update(|_, cx| {
            cx.subscribe(&page, move |_, button: &NoteButton, _| seen.borrow_mut().push(*button))
                .detach();
        });
        let told = |os: &'static str, causes: &[PermissionCause], window: &mut VisualTestContext| {
            page.update_in(window, |page, _, cx| {
                page.as_on(os);
                page.set_permissions(
                    &PermissionsView {
                        causes: causes.to_vec(),
                    },
                    cx,
                );
                cx.notify();
            });
            draw(window);
            (
                window.debug_bounds(OFFER).is_some(),
                window.debug_bounds(GRANTED).is_some(),
            )
        };

        assert_eq!(
            told("macos", &[], window),
            (false, false),
            "nothing before the service told"
        );
        assert_eq!(told("macos", &[AccessibilityMissing], window), (true, false));
        // The Focus Mode row is the last of the page, and the mark of a row is that of the one drawn last.
        let row = window.debug_bounds("setting-row").expect("a row");
        let offer = window.debug_bounds(OFFER).expect("drawn");
        assert!(
            row.top() < offer.top() && offer.bottom() < row.bottom(),
            "{offer:?} in {row:?}"
        );
        let _ = queue.try_iter().count();
        let button = window
            .debug_bounds("performance-accessibility-note-button")
            .expect("the offer has its button");
        window.simulate_click(button.center(), Modifiers::none());
        draw(window);
        assert_eq!(*pressed.borrow(), [NoteButton(SettingsPane::Accessibility)]);
        assert_eq!(
            queue.try_iter().collect::<Vec<PortalRequest>>(),
            [],
            "the page itself asks nothing"
        );

        assert_eq!(told("macos", &[AccessibilityGranted], window), (false, true));
        assert_eq!(
            told("macos", &[AccessibilityMissing, AccessibilityGranted], window),
            (true, false),
            "never both"
        );
        assert_eq!(told("macos", &[PermissionCause::RevealDesktop], window), (false, false));
        for os in ["windows", "linux"] {
            for cause in [AccessibilityMissing, AccessibilityGranted] {
                assert_eq!(told(os, &[cause], window), (false, false), "{os} {cause:?}");
            }
        }
    }
}
