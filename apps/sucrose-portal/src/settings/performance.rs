//! The Performance page (UI-SPEC "Settings pages", PERF-01, D-26): the performance rules in the legacy order. Every control
//! sends a SettingChange and shows only what the service broadcast; a refused change shows the broadcast value again.
//! The service is the only writer of the rules (D-25) and clamps every value; the page clamps for display only.

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    input::{Input, InputEvent},
    switch::Switch,
};
use gpui_kit::*;
use sucrose_core::settings::{FullScreenAction, PauseKind, RuleCondition};
use sucrose_ipc::portal::{PortalRequest, PortalSettings, SettingChange};

use super::{
    row::{
        Choice, ChoiceSelect, ControlState, NUMBER_WIDTH, NumberField, SELECT_WIDTH, SettingRow, choice_select,
        control_state, footer_line, label_text, on_choice, select_box, show_choice,
    },
    wallpaper::info_alert,
};
use crate::{i18n::tr, ipc::ServiceLink};

/// The rules the page shows, in the order of its rows.
pub const RULES: [RuleCondition; 1] = [RuleCondition::Processor];

/// The localization keys of a rule's row: its title and its description.
pub fn rule_keys(condition: RuleCondition) -> (&'static str, &'static str) {
    match condition {
        RuleCondition::Processor => (
            "Portal.PerformanceSettingPage.Processor",
            "Portal.PerformanceSettingPage.Processor.Description",
        ),
        // The other rules get their rows with the rest of the page.
        _ => (
            "Portal.PerformanceSettingPage.Processor",
            "Portal.PerformanceSettingPage.Processor.Description",
        ),
    }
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

/// The percentage fields of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usage {
    /// Processor Usage (%).
    Processor,
}

impl Usage {
    /// Every field, in the order of `PerformancePage::usages`.
    const ALL: [Self; 1] = [Self::Processor];

    /// The least and the most value the field takes (the legacy NumberBox range).
    pub fn range(self) -> (u8, u8) {
        (0, 100)
    }

    /// The value the service reported for this field.
    pub fn value(self, settings: &PortalSettings) -> u8 {
        match self {
            Self::Processor => settings.performance.processor_usage,
        }
    }

    /// The change that sets this field to `value`.
    pub fn change(self, value: u8) -> SettingChange {
        match self {
            Self::Processor => SettingChange::ProcessorUsage(value),
        }
    }

    /// The field a change belongs to, if it belongs to one.
    pub fn of(change: &SettingChange) -> Option<Self> {
        match change {
            SettingChange::ProcessorUsage(_) => Some(Self::Processor),
            _ => None,
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Processor => 0,
        }
    }
}

/// The Performance settings page.
pub struct PerformancePage {
    link: ServiceLink,
    settings: Option<PortalSettings>,
    connected: bool,
    /// The Pause Rule select.
    pause: ChoiceSelect<PauseKind>,
    /// The action select of each rule, in the order of [`RULES`].
    actions: Vec<(RuleCondition, ChoiceSelect<FullScreenAction>)>,
    /// The percentage fields, in the order of `Usage::ALL`.
    usages: [NumberField; 1],
    _subscriptions: Vec<Subscription>,
}

impl PerformancePage {
    /// A page that shows skeletons until the service reports the settings.
    pub fn new(link: ServiceLink, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pause = choice_select(pause_choices(), None, window, cx);
        let mut subscriptions = vec![on_choice(&pause, window, cx, |this, kind, _, _| {
            this.send(SettingChange::PausePerformanceType(kind));
        })];
        let mut actions = Vec::new();
        for condition in RULES {
            let select = choice_select(action_choices(), None, window, cx);
            subscriptions.push(on_choice(&select, window, cx, move |this, action, _, _| {
                this.send(action_change(condition, action));
            }));
            actions.push((condition, select));
        }
        let usages = Usage::ALL.map(|usage| {
            let (min, max) = usage.range();
            NumberField::new(min, max, window, cx)
        });
        // Enter and leaving the field commit what was typed (UI-SPEC: not per keystroke).
        for usage in Usage::ALL {
            subscriptions.push(cx.subscribe_in(
                &usages[usage.index()].state,
                window,
                move |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        this.commit(usage, window, cx);
                    }
                },
            ));
        }
        Self {
            link,
            settings: None,
            connected: false,
            pause,
            actions,
            usages,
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

    /// The service reported every setting (Welcome): every control shows its value.
    pub fn load(&mut self, settings: &PortalSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.settings = Some(settings.clone());
        show_choice(&self.pause, &settings.performance.pause, window, cx);
        for (condition, select) in &self.actions {
            show_choice(select, &action_of(settings, *condition), window, cx);
        }
        for usage in Usage::ALL {
            self.usages[usage.index()].show(usage.value(settings), window, cx);
        }
        cx.notify();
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
        match change {
            SettingChange::PausePerformanceType(_) => {
                show_choice(&self.pause, &settings.performance.pause, window, cx);
            }
            SettingChange::PerformanceAction { condition, .. } => {
                if let Some((_, select)) = self.actions.iter().find(|(known, _)| known == condition) {
                    show_choice(select, &action_of(settings, *condition), window, cx);
                }
            }
            other => {
                if let Some(usage) = Usage::of(other) {
                    self.usages[usage.index()].show(usage.value(settings), window, cx);
                }
            }
        }
        cx.notify();
    }

    /// Whether the cursor is in a field or select of this page (Escape then belongs to it).
    pub fn field_focused(&self, window: &Window, cx: &App) -> bool {
        self.usages.iter().any(|field| field.focused(window, cx))
            || self.pause.read(cx).focus_handle(cx).contains_focused(window, cx)
            || self
                .actions
                .iter()
                .any(|(_, select)| select.read(cx).focus_handle(cx).contains_focused(window, cx))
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

    /// Commits a percentage field: the clamped value is shown and sent when it differs from the broadcast one.
    fn commit(&mut self, usage: Usage, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else { return };
        let previous = usage.value(settings);
        let field = &self.usages[usage.index()];
        if self.state() != ControlState::Enabled {
            field.show(previous, window, cx);
            return;
        }
        if let Some(value) = field.commit(previous, window, cx) {
            self.link.send(PortalRequest::Change(usage.change(value)));
        }
    }

    fn number_input(&self, usage: Usage) -> impl IntoElement {
        div()
            .w(px(NUMBER_WIDTH))
            .child(Input::new(&self.usages[usage.index()].state).disabled(self.state().disabled()))
    }

    /// The action select of `condition`.
    fn action_select(&self, condition: RuleCondition) -> Option<&ChoiceSelect<FullScreenAction>> {
        self.actions
            .iter()
            .find(|(known, _)| *known == condition)
            .map(|(_, select)| select)
    }

    /// The row of a rule: its title and description over the action select, then its footer lines.
    fn rule_row(&self, condition: RuleCondition, footer: Vec<AnyElement>, cx: &App) -> AnyElement {
        let (title, description) = rule_keys(condition);
        let state = self.state();
        let mut row = SettingRow::new(tr(title), Some(tr(description))).state(state);
        if let Some(select) = self.action_select(condition) {
            row = row.control(select_box(select, state.disabled()), SELECT_WIDTH);
        }
        for line in footer {
            row = row.footer(line);
        }
        row.build(cx)
    }

    /// The Performance Counters row: the switch and the note that no rule works while it is off.
    fn counter_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state();
        let on = self
            .settings
            .as_ref()
            .is_some_and(|settings| settings.performance.counter);
        let switch = Switch::new("performance-counter")
            .checked(on)
            .disabled(state.disabled())
            .accessibility_label(tr("Portal.PerformanceSettingPage.Counter"))
            .on_click(cx.listener(|this, value: &bool, _, _| this.send(SettingChange::PerformanceCounter(*value))));
        SettingRow::new(
            tr("Portal.PerformanceSettingPage.Counter"),
            Some(tr("Portal.PerformanceSettingPage.Counter.Description")),
        )
        .control(switch, 40.)
        .footer(info_alert(tr("Portal.PerformanceSettingPage.Counter.CounterHint"), cx))
        .state(state)
        .build(cx)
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let processor = self.rule_row(
            RuleCondition::Processor,
            vec![footer_line(
                label_text("Portal.PerformanceSettingPage.Processor.ProcessorUsage"),
                self.number_input(Usage::Processor).into_any_element(),
            )],
            cx,
        );
        super::column(
            "settings-performance",
            vec![
                super::group(
                    tr("Portal.MainWindow.MenuPerformance"),
                    vec![self.counter_row(cx), self.pause_row(cx)],
                ),
                super::group(tr("Portal.Area.SystemResources"), vec![processor]),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use sucrose_core::settings::{FullScreenAction, PauseKind, RuleCondition};
    use sucrose_ipc::portal::{PortalRequest, PortalSettings, SettingChange};

    use super::{RULES, Usage, action_change, action_choices, action_of, pause_choices, rule_keys};

    fn settings() -> PortalSettings {
        PortalSettings {
            app_visible: true,
            app_exit: false,
            run_startup: 0,
            theme_mode: sucrose_core::settings::ThemeMode::default(),
            backdrop: sucrose_core::settings::Backdrop::default(),
            background_image: String::new(),
            background_stretch: sucrose_core::settings::Stretch::default(),
            background_opacity: 0,
            library_pagination: 1,
            adaptive_layout: 0,
            adaptive_margin: 5,
            library_preview: false,
            library_preview_hide: false,
            library_sort_mode: sucrose_core::settings::SortMode::default(),
            library_sort_kind: sucrose_core::settings::SortKind::default(),
            library_location: String::new(),
            library_move: false,
            delete_corrupt: false,
            hint_tray_icon: false,
            gif_engine: sucrose_core::settings::EngineType::default(),
            url_engine: sucrose_core::settings::EngineType::default(),
            web_engine: sucrose_core::settings::EngineType::default(),
            video_engine: sucrose_core::settings::EngineType::default(),
            youtube_engine: sucrose_core::settings::EngineType::default(),
            application_engine: sucrose_core::settings::EngineType::default(),
            wallpaper_loop: true,
            wallpaper_shuffle: true,
            hardware_acceleration: true,
            input_type: sucrose_core::settings::InputType::default(),
            input_module_type: sucrose_core::settings::InputModuleType::default(),
            input_desktop: false,
            allow_invalid_certificates: false,
            developer_mode: false,
            developer_port: 0,
            webview_smartscreen: false,
            screen_device: String::new(),
            display_screen_type: sucrose_core::settings::DisplayScreenType::PerDisplay,
            screen_type: sucrose_core::settings::ScreenArea::default(),
            stretch: sucrose_core::settings::Stretch::default(),
            performance: Box::default(),
            sound: sucrose_ipc::portal::SoundView::default(),
        }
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
        let mut shown = settings();
        shown.performance.apply(&SettingChange::ProcessorUsage(70));
        assert_eq!(Usage::Processor.value(&shown), 70);
        assert_eq!(Usage::Processor.range(), (0, 100));
        assert_eq!(Usage::Processor.change(55), SettingChange::ProcessorUsage(55));
        assert_eq!(Usage::of(&SettingChange::ProcessorUsage(1)), Some(Usage::Processor));
        assert_eq!(Usage::of(&SettingChange::MemoryUsage(1)), None);
    }

    #[test]
    fn performance_the_first_rows_are_the_processor_rule_with_its_legacy_keys() {
        assert_eq!(RULES, [RuleCondition::Processor]);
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
}
