//! The performance governor (PERF-01, PERF-06, D-24, D-25): the pure state machine behind every performance rule.
//! The service reads the signals of the armed conditions, feeds them in with [Governor::evaluate] and performs the
//! renderer actions that come out, so every rule is tested without a desktop.

use sucrose_config::model::Backgroundog;
use sucrose_core::settings::{PerformanceType, RuleCondition};

use crate::fullscreen::{
    ActionScope, Debounce, RECOVER_SAMPLES, RuleAction, TRIGGER_SAMPLES, action_scope, plan_action,
};

/// The loop timer that evaluates the rules. It only exists while a rule is armed (D-008).
pub const GOVERNOR_TIMER: u32 = 3;

/// How often the polled conditions are sampled, as in the legacy Backgroundog.
pub const GOVERNOR_POLL_MS: u32 = 1000;

/// The rules of the settings: what each condition does and the thresholds it reads.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleSet {
    counter: bool,
    actions: [PerformanceType; 15],
    scope: ActionScope,
    memory_usage: u8,
    processor_usage: u8,
    graphic_usage: u8,
    battery_usage: u8,
    ping_value: u16,
    upload_value: u32,
    upload_bytes: f64,
    download_value: u32,
    download_bytes: f64,
}

impl RuleSet {
    /// The rules of `Backgroundog`.
    pub fn from_settings(settings: &Backgroundog) -> Self {
        let mut actions = [PerformanceType::Resume; 15];
        for condition in RuleCondition::ORDER {
            actions[condition as usize] = match condition {
                RuleCondition::Lock => settings.lock_performance,
                RuleCondition::Focus => settings.focus_performance,
                RuleCondition::Sleep => settings.sleep_performance,
                RuleCondition::Memory => settings.memory_performance,
                RuleCondition::Remote => settings.remote_performance,
                RuleCondition::Battery => settings.battery_performance,
                RuleCondition::Console => settings.console_performance,
                RuleCondition::Graphic => settings.graphic_performance,
                RuleCondition::Network => settings.network_performance,
                RuleCondition::Session => settings.session_performance,
                RuleCondition::Virtual => settings.virtual_performance,
                RuleCondition::Processor => settings.processor_performance,
                RuleCondition::FullScreen => settings.fullscreen,
                RuleCondition::ScreenSaver => settings.screen_saver_performance,
                RuleCondition::BatterySaver => settings.battery_saver_performance,
            };
        }
        Self {
            counter: settings.performance_counter,
            actions,
            scope: action_scope(settings.full_screen_scope),
            memory_usage: settings.memory_usage,
            processor_usage: settings.processor_usage,
            graphic_usage: settings.graphic_usage,
            battery_usage: settings.battery_usage,
            ping_value: settings.ping_value,
            upload_value: settings.upload_value,
            upload_bytes: storage_bytes(settings.upload_value, &settings.upload_type),
            download_value: settings.download_value,
            download_bytes: storage_bytes(settings.download_value, &settings.download_type),
        }
    }

    /// What `condition` does to the wallpaper.
    pub fn action(&self, condition: RuleCondition) -> PerformanceType {
        self.actions[condition as usize]
    }

    /// Whether `condition` is evaluated: the counter is on and its action is not Resume.
    pub fn is_armed(&self, condition: RuleCondition) -> bool {
        self.counter && self.action(condition) != PerformanceType::Resume
    }

    /// What the armed conditions need the service to read or register (D-008, D-24): nothing is registered or sampled
    /// for a condition that is not armed.
    pub fn needs(&self) -> Needs {
        let armed = |condition| self.is_armed(condition);
        Needs {
            session: [
                RuleCondition::Lock,
                RuleCondition::Console,
                RuleCondition::Session,
                RuleCondition::Remote,
            ]
            .into_iter()
            .any(armed),
            power: armed(RuleCondition::Sleep),
            polled: RuleCondition::ORDER
                .into_iter()
                .filter(|condition| armed(*condition) && is_polled(*condition))
                .collect(),
        }
    }

    /// The armed conditions in the legacy order, for the log.
    pub fn armed_conditions(&self) -> Vec<RuleCondition> {
        RuleCondition::ORDER
            .into_iter()
            .filter(|condition| self.is_armed(*condition))
            .collect()
    }

    /// Whether the performance counters run at all (`PerformanceCounter`); off, no rule is evaluated.
    pub fn counter(&self) -> bool {
        self.counter
    }

    /// Whether any condition is evaluated; with none, no governor and no timer exist (D-008).
    pub fn armed(&self) -> bool {
        RuleCondition::ORDER
            .into_iter()
            .any(|condition| self.is_armed(condition))
    }
}

/// What a [`RuleSet`] needs from the OS: the notifications to register and the signals to sample on the 1 s tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Needs {
    /// Session notifications (lock, user switch, log out, remote connect) are needed.
    pub session: bool,
    /// Suspend and resume notifications are needed.
    pub power: bool,
    /// The armed conditions whose signal can only be sampled, in the legacy order.
    pub polled: Vec<RuleCondition>,
}

impl Needs {
    /// Whether the 1 s timer has to run for the sampled conditions alone.
    pub fn timer(&self) -> bool {
        !self.polled.is_empty()
    }
}

/// Whether the signal of `condition` is sampled on the tick. The OS announces lock, sleep, user switch and log out as
/// events; the screen saver is announced by no event, so it is read on the tick although it acts at once.
fn is_polled(condition: RuleCondition) -> bool {
    !matches!(
        condition,
        RuleCondition::Lock | RuleCondition::Sleep | RuleCondition::Console | RuleCondition::Session
    )
}

/// Whether the desktop has the focus, given the class of the foreground window: the desktop is in front when the class is
/// Progman, WorkerW or SHELLDLL_DefView, or when there is no foreground window at all (PERF-04). Any other class, the
/// taskbar's Shell_TrayWnd included, is another window. On macOS the class is the bundle identifier of the application
/// in front, so none is the desktop's: the desktop is in front only when there is no foreground window, which is what
/// Finder in front without a window gives (the approximation of 06-CONTEXT D-13).
pub fn desktop_has_focus(foreground_class: Option<&str>) -> bool {
    foreground_class.is_none_or(sucrose_platform::input::is_desktop_class)
}

/// The size in bytes of `value` in the legacy `StorageType` unit `unit` (Bit, Byte, Kilobyte up to Yottabyte, base 1024
/// as the C# Palila mode does); a name this build does not know counts as bytes.
pub fn storage_bytes(value: u32, unit: &str) -> f64 {
    let factor = match unit {
        "Bit" => 0.125,
        "Kilobyte" => 1024_f64,
        "Megabyte" => 1024_f64.powi(2),
        "Gigabyte" => 1024_f64.powi(3),
        "Terabyte" => 1024_f64.powi(4),
        "Petabyte" => 1024_f64.powi(5),
        "Exabyte" => 1024_f64.powi(6),
        "Zetabyte" => 1024_f64.powi(7),
        "Yottabyte" => 1024_f64.powi(8),
        _ => 1.0,
    };
    f64::from(value) * factor
}

/// What the power state says, when the PC has a battery or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerSample {
    /// Whether the PC has a battery at all.
    pub has_battery: bool,
    /// Whether it is plugged in.
    pub on_ac: bool,
    /// The charge in percent, `None` when the OS does not say.
    pub percent: Option<u8>,
    /// Whether battery saver is on.
    pub saver_on: bool,
}

/// What the network measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NetworkSample {
    /// The ping in milliseconds, `None` when the host did not answer.
    pub ping_ms: Option<u64>,
    /// The upload speed in bytes per second.
    pub upload_bps: f64,
    /// The download speed in bytes per second.
    pub download_bps: f64,
}

/// What the service read this evaluation. Only the signals of armed conditions are read (D-24); the default is
/// nothing happening: unlocked, the desktop focused, awake, the console connected, logged on, no readings.
#[derive(Debug, Clone, PartialEq)]
pub struct Signals {
    /// The session is locked.
    pub locked: bool,
    /// The desktop (not another window) has the focus.
    pub desktop_focused: bool,
    /// The PC is going to sleep.
    pub asleep: bool,
    /// The memory load in percent, `None` when it could not be read.
    pub memory_load: Option<f32>,
    /// A remote desktop session is connected.
    pub remote_session: bool,
    /// A remote-control tool runs.
    pub remote_tool: bool,
    /// The power state, `None` when it could not be read.
    pub power: Option<PowerSample>,
    /// The console session is connected (false while another user is switched in).
    pub console_connected: bool,
    /// The graphics load in percent, `None` when it could not be read.
    pub gpu_load: Option<f32>,
    /// The network measurement, `None` when it could not be read.
    pub network: Option<NetworkSample>,
    /// The user is logged on (false while logging out).
    pub logged_on: bool,
    /// A virtual machine or emulator application runs.
    pub virtual_app: bool,
    /// The processor load in percent, `None` when it could not be read.
    pub cpu_load: Option<f32>,
    /// The ids of the monitors a fullscreen window covers now.
    pub fullscreen: Vec<String>,
    /// The screen saver runs.
    pub screen_saver: bool,
}

impl Default for Signals {
    fn default() -> Self {
        Self {
            locked: false,
            desktop_focused: true,
            asleep: false,
            memory_load: None,
            remote_session: false,
            remote_tool: false,
            power: None,
            console_connected: true,
            gpu_load: None,
            network: None,
            logged_on: true,
            virtual_app: false,
            cpu_load: None,
            fullscreen: Vec::new(),
            screen_saver: false,
        }
    }
}

/// The three sub-checks of the network condition, in the order the legacy rule tries them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NetworkCheck {
    Ping,
    Upload,
    Download,
}

impl NetworkCheck {
    const ORDER: [Self; 3] = [Self::Ping, Self::Upload, Self::Download];
}

/// The rule that acts now.
#[derive(Debug, Clone)]
struct Active {
    condition: RuleCondition,
    action: PerformanceType,
    scope: ActionScope,
    acted: Vec<String>,
}

/// The samples an event condition needs to act or recover: one, the OS already said it happened.
const IMMEDIATE_SAMPLES: u8 = 1;

/// The state machine of all conditions: one debounce each, the first completed one in the legacy order acts.
#[derive(Debug, Clone)]
pub struct Governor {
    rules: RuleSet,
    debounces: Vec<Debounce>,
    active: Option<Active>,
    /// The sub-check that made the network condition act: only it decides the recovery.
    network_check: Option<NetworkCheck>,
}

impl Governor {
    /// A governor with nothing active.
    pub fn new(rules: RuleSet) -> Self {
        Self {
            rules,
            debounces: RuleCondition::ORDER.into_iter().map(debounce_of).collect(),
            active: None,
            network_check: None,
        }
    }

    /// Replaces the rules after a settings change: what is active stays until its recovery, which a rule now set to
    /// Resume or a counter now off lets happen after the usual 3 samples. An active condition whose action changed
    /// between Close and Pause is still undone the way it was done.
    pub fn reconfigure(&mut self, rules: RuleSet) {
        self.rules = rules;
        for condition in RuleCondition::ORDER {
            let acts = self.active.as_ref().is_some_and(|active| active.condition == condition);
            if !acts && !self.rules.is_armed(condition) {
                self.debounces[condition as usize] = debounce_of(condition);
            }
        }
    }

    /// Lets go of what the active condition does at once, without the recovery debounce, and forgets every count: the
    /// PerformanceCounter switch went off. Returns what to do to the renderers, empty when nothing acted.
    pub fn release(&mut self, all: &[String]) -> Vec<(String, RuleAction)> {
        self.debounces = RuleCondition::ORDER.into_iter().map(debounce_of).collect();
        self.network_check = None;
        match self.active.take() {
            Some(active) => plan_action(active.action, active.scope, false, &active.acted, all),
            None => Vec::new(),
        }
    }

    /// Whether any condition of the current rules is evaluated; when none is and nothing acts, the governor has no
    /// reason to exist (D-008).
    pub fn armed(&self) -> bool {
        self.rules.armed()
    }

    /// What the armed rules need from the OS now.
    pub fn needs(&self) -> Needs {
        self.rules.needs()
    }

    /// Whether the signal of `condition` has to be read.
    pub fn reads(&self, condition: RuleCondition) -> bool {
        self.rules.is_armed(condition)
    }

    /// One evaluation: `all` are the monitors that have a renderer, `poll` is true on the 1 s tick. Returns what to
    /// do to the renderers, empty except when a condition becomes active or recovers.
    ///
    /// Each condition counts its own polls: one that is still counting does not hold back a later one that has
    /// completed, and when several complete together the legacy order wins (D-25). While a condition is active only
    /// its recovery is evaluated.
    pub fn evaluate(&mut self, signals: &Signals, all: &[String], poll: bool) -> Vec<(String, RuleAction)> {
        if let Some(active) = &self.active {
            return self.recover(active.condition, signals, all, poll);
        }
        let mut winner = None;
        for condition in RuleCondition::ORDER {
            if !self.rules.is_armed(condition) || !(poll || condition.is_immediate()) {
                continue;
            }
            let Some(holds) = self.holds(condition, signals) else {
                continue;
            };
            if self.debounces[condition as usize].feed(holds) == Some(true) && winner.is_none() {
                winner = Some(condition);
            }
        }
        let Some(condition) = winner else {
            return Vec::new();
        };
        // The others start over: while this one acts only its recovery counts.
        for other in RuleCondition::ORDER {
            if other != condition {
                self.debounces[other as usize] = debounce_of(other);
            }
        }
        if condition == RuleCondition::Network {
            self.network_check = signals.network.and_then(|sample| self.triggering_check(&sample));
        }
        let action = self.rules.action(condition);
        let scope = if condition == RuleCondition::FullScreen {
            self.rules.scope
        } else {
            ActionScope::AllMonitors
        };
        let affected: &[String] = if condition == RuleCondition::FullScreen {
            &signals.fullscreen
        } else {
            all
        };
        let plan = plan_action(action, scope, true, affected, all);
        self.active = Some(Active {
            condition,
            action,
            scope,
            acted: plan.iter().map(|(id, _)| id.clone()).collect(),
        });
        plan
    }

    /// One evaluation while `condition` acts: its recovery debounce advances, and a recovery undoes what was done, on the
    /// monitors it was done to.
    fn recover(
        &mut self,
        condition: RuleCondition,
        signals: &Signals,
        all: &[String],
        poll: bool,
    ) -> Vec<(String, RuleAction)> {
        if !(poll || condition.is_immediate()) {
            return Vec::new();
        }
        let still = if self.rules.is_armed(condition) {
            self.holds(condition, signals)
        } else {
            // The rule was switched off while it acted.
            Some(false)
        };
        let Some(still) = still else {
            return Vec::new();
        };
        if self.debounces[condition as usize].feed(still) != Some(false) {
            return Vec::new();
        }
        let Some(active) = self.active.take() else {
            return Vec::new();
        };
        self.network_check = None;
        plan_action(active.action, active.scope, false, &active.acted, all)
    }

    /// Whether `condition` holds in `signals`; `None` when its signal was not read, which neither triggers nor recovers.
    fn holds(&self, condition: RuleCondition, signals: &Signals) -> Option<bool> {
        let rules = &self.rules;
        match condition {
            RuleCondition::Lock => Some(signals.locked),
            RuleCondition::Focus => Some(!signals.desktop_focused),
            RuleCondition::Sleep => Some(signals.asleep),
            RuleCondition::Memory => load_holds(signals.memory_load, rules.memory_usage),
            RuleCondition::Remote => Some(signals.remote_session || signals.remote_tool),
            RuleCondition::Battery => {
                let power = signals.power?;
                if !power.has_battery || power.on_ac || rules.battery_usage == 0 {
                    return Some(false);
                }
                power.percent.map(|percent| percent <= rules.battery_usage)
            }
            RuleCondition::Console => Some(!signals.console_connected),
            RuleCondition::Graphic => load_holds(signals.gpu_load, rules.graphic_usage),
            RuleCondition::Network => {
                let sample = signals.network?;
                match self.network_check {
                    // While it acts only the sub-check that triggered it counts.
                    Some(check) => self.network_holds(check, &sample),
                    None => {
                        let results = NetworkCheck::ORDER.map(|check| self.network_holds(check, &sample));
                        if results.contains(&Some(true)) {
                            Some(true)
                        } else if results.contains(&Some(false)) {
                            Some(false)
                        } else {
                            None
                        }
                    }
                }
            }
            RuleCondition::Session => Some(!signals.logged_on),
            RuleCondition::Virtual => Some(signals.virtual_app),
            RuleCondition::Processor => load_holds(signals.cpu_load, rules.processor_usage),
            RuleCondition::FullScreen => Some(!signals.fullscreen.is_empty()),
            RuleCondition::ScreenSaver => Some(signals.screen_saver),
            RuleCondition::BatterySaver => signals.power.map(|power| power.has_battery && power.saver_on),
        }
    }

    /// Whether the sub-check `check` of the network condition holds. A check counts only when its threshold is above
    /// 0 (a ping of 0 never shadows the upload and download checks); an unread ping is unknown.
    fn network_holds(&self, check: NetworkCheck, sample: &NetworkSample) -> Option<bool> {
        let rules = &self.rules;
        match check {
            NetworkCheck::Ping if rules.ping_value == 0 => Some(false),
            NetworkCheck::Ping => sample.ping_ms.map(|ping| ping >= u64::from(rules.ping_value)),
            NetworkCheck::Upload if rules.upload_value == 0 => Some(false),
            NetworkCheck::Upload => Some(sample.upload_bps >= rules.upload_bytes),
            NetworkCheck::Download if rules.download_value == 0 => Some(false),
            NetworkCheck::Download => Some(sample.download_bps >= rules.download_bytes),
        }
    }

    /// The first sub-check, in the legacy order, that holds in `sample`.
    fn triggering_check(&self, sample: &NetworkSample) -> Option<NetworkCheck> {
        NetworkCheck::ORDER
            .into_iter()
            .find(|check| self.network_holds(*check, sample) == Some(true))
    }

    /// The sub-check that holds the network condition (`Ping`, `Upload` or `Download`), `None` while it does not act.
    pub fn network_kind(&self) -> Option<&'static str> {
        self.network_check.map(|check| match check {
            NetworkCheck::Ping => "Ping",
            NetworkCheck::Upload => "Upload",
            NetworkCheck::Download => "Download",
        })
    }

    /// The condition that acts now and its action.
    pub fn state(&self) -> Option<(RuleCondition, PerformanceType)> {
        self.active.as_ref().map(|active| (active.condition, active.action))
    }

    /// Whether the renderer of `monitor` has to stay closed, for a monitor that appears while a rule is active.
    pub fn closes(&self, monitor: &str) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.action == PerformanceType::Close && active.acts_on(monitor))
    }

    /// Whether the renderer of `monitor` has to be paused, for a renderer that connects while a rule is active.
    pub fn pauses(&self, monitor: &str) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.action == PerformanceType::Pause && active.acts_on(monitor))
    }
}

/// Whether a load of `load` percent reaches `limit`: at the limit it triggers, a limit of 0 never does, an unread load is
/// unknown.
fn load_holds(load: Option<f32>, limit: u8) -> Option<bool> {
    load.map(|load| limit > 0 && load >= f32::from(limit))
}

/// The debounce of `condition`: the event conditions act at once, the polled ones after 5 samples and recover after 3.
fn debounce_of(condition: RuleCondition) -> Debounce {
    if condition.is_immediate() {
        Debounce::new(IMMEDIATE_SAMPLES, IMMEDIATE_SAMPLES)
    } else {
        Debounce::new(TRIGGER_SAMPLES, RECOVER_SAMPLES)
    }
}

impl Active {
    fn acts_on(&self, monitor: &str) -> bool {
        self.scope == ActionScope::AllMonitors || self.acted.iter().any(|id| id == monitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    fn acts(list: &[(&str, RuleAction)]) -> Vec<(String, RuleAction)> {
        list.iter().map(|(id, action)| ((*id).to_owned(), *action)).collect()
    }

    /// Every action Resume, the counter on: nothing is armed until a test arms what it needs.
    fn quiet() -> Backgroundog {
        Backgroundog {
            performance_counter: true,
            screen_saver_performance: PerformanceType::Resume,
            session_performance: PerformanceType::Resume,
            console_performance: PerformanceType::Resume,
            sleep_performance: PerformanceType::Resume,
            lock_performance: PerformanceType::Resume,
            ..Backgroundog::default()
        }
    }

    fn memory_rule(action: PerformanceType, usage: u8) -> Governor {
        let settings = Backgroundog {
            memory_performance: action,
            memory_usage: usage,
            ..quiet()
        };
        Governor::new(RuleSet::from_settings(&settings))
    }

    fn fullscreen_rule(action: PerformanceType, scope: ActionScope) -> Governor {
        let mut rules = RuleSet::from_settings(&Backgroundog {
            fullscreen: action,
            ..quiet()
        });
        rules.scope = scope;
        Governor::new(rules)
    }

    fn memory(load: f32) -> Signals {
        Signals {
            memory_load: Some(load),
            ..Signals::default()
        }
    }

    fn covering(monitors: &[&str]) -> Signals {
        Signals {
            fullscreen: ids(monitors),
            ..Signals::default()
        }
    }

    #[test]
    fn a_memory_rule_pauses_on_the_fifth_poll_and_resumes_on_the_third() {
        let mut governor = memory_rule(PerformanceType::Pause, 50);
        let all = ids(&["A", "B"]);

        for _ in 0..4 {
            assert!(governor.evaluate(&memory(60.0), &all, true).is_empty());
        }
        assert_eq!(
            governor.evaluate(&memory(60.0), &all, true),
            acts(&[("A", RuleAction::Pause), ("B", RuleAction::Pause)])
        );
        assert_eq!(governor.state(), Some((RuleCondition::Memory, PerformanceType::Pause)));
        assert!(governor.pauses("A") && governor.pauses("B"));
        assert!(governor.evaluate(&memory(40.0), &all, true).is_empty());
        assert!(governor.evaluate(&memory(40.0), &all, true).is_empty());
        assert_eq!(
            governor.evaluate(&memory(40.0), &all, true),
            acts(&[("A", RuleAction::Resume), ("B", RuleAction::Resume)])
        );
        assert_eq!(governor.state(), None);
    }

    #[test]
    fn a_memory_load_exactly_at_the_threshold_triggers_and_one_below_it_recovers() {
        let mut governor = memory_rule(PerformanceType::Pause, 50);
        let all = ids(&["A"]);

        for _ in 0..TRIGGER_SAMPLES {
            governor.evaluate(&memory(50.0), &all, true);
        }
        assert!(governor.state().is_some(), "50 at a threshold of 50 triggers");
        for _ in 0..RECOVER_SAMPLES - 1 {
            governor.evaluate(&memory(49.9), &all, true);
        }
        assert!(governor.state().is_some());
        governor.evaluate(&memory(49.9), &all, true);
        assert_eq!(governor.state(), None);
    }

    #[test]
    fn a_threshold_of_zero_never_triggers_and_an_unread_value_changes_nothing() {
        let all = ids(&["A"]);
        let mut zero = memory_rule(PerformanceType::Pause, 0);
        for _ in 0..20 {
            assert!(zero.evaluate(&memory(100.0), &all, true).is_empty());
        }
        let mut unread = memory_rule(PerformanceType::Pause, 50);
        for _ in 0..20 {
            assert!(unread.evaluate(&Signals::default(), &all, true).is_empty());
        }
        for _ in 0..TRIGGER_SAMPLES {
            unread.evaluate(&memory(90.0), &all, true);
        }
        assert!(unread.state().is_some());
        for _ in 0..20 {
            unread.evaluate(&Signals::default(), &all, true);
        }
        assert!(unread.state().is_some(), "an unread value does not recover the rule");
    }

    #[test]
    fn a_rule_set_is_armed_only_with_the_counter_on_and_an_action() {
        assert!(!RuleSet::from_settings(&quiet()).armed());
        let memory = Backgroundog {
            memory_performance: PerformanceType::Close,
            ..quiet()
        };
        assert!(RuleSet::from_settings(&memory).armed());
        let counter_off = Backgroundog {
            performance_counter: false,
            ..memory
        };
        assert!(!RuleSet::from_settings(&counter_off).armed());
    }

    #[test]
    fn a_resume_rule_never_acts() {
        let mut governor = fullscreen_rule(PerformanceType::Resume, ActionScope::AllMonitors);
        let all = ids(&["A"]);

        for _ in 0..10 {
            assert!(governor.evaluate(&covering(&["A"]), &all, true).is_empty());
        }
        assert!(!governor.pauses("A"));
    }

    #[test]
    fn a_fullscreen_rule_acts_on_the_fifth_positive_sample_and_undoes_it_on_the_third_negative_one() {
        let mut governor = fullscreen_rule(PerformanceType::Pause, ActionScope::AllMonitors);
        let (covered, all) = (covering(&["A"]), ids(&["A", "B"]));

        for _ in 0..4 {
            assert!(governor.evaluate(&covered, &all, true).is_empty());
        }
        assert_eq!(
            governor.evaluate(&covered, &all, true),
            acts(&[("A", RuleAction::Pause), ("B", RuleAction::Pause)])
        );
        assert!(governor.pauses("A") && governor.pauses("B"));
        assert!(governor.evaluate(&covered, &all, true).is_empty());
        assert!(governor.evaluate(&Signals::default(), &all, true).is_empty());
        assert!(governor.evaluate(&Signals::default(), &all, true).is_empty());
        assert_eq!(
            governor.evaluate(&Signals::default(), &all, true),
            acts(&[("A", RuleAction::Resume), ("B", RuleAction::Resume)])
        );
        assert!(!governor.pauses("A"));
    }

    #[test]
    fn a_fullscreen_rule_of_the_affected_scope_resumes_the_monitor_it_paused_even_if_the_window_moved() {
        let mut governor = fullscreen_rule(PerformanceType::Pause, ActionScope::AffectedMonitor);
        let all = ids(&["A", "B"]);
        for _ in 0..TRIGGER_SAMPLES {
            governor.evaluate(&covering(&["A"]), &all, true);
        }

        assert!(governor.pauses("A"));
        assert!(!governor.pauses("B"));
        // The window moved to B, then went away: the recovery still undoes what was done, on A.
        governor.evaluate(&covering(&["B"]), &all, true);
        governor.evaluate(&Signals::default(), &all, true);
        governor.evaluate(&Signals::default(), &all, true);
        assert_eq!(
            governor.evaluate(&Signals::default(), &all, true),
            acts(&[("A", RuleAction::Resume)])
        );
    }

    #[test]
    fn a_close_rule_closes_then_respawns_and_does_not_ask_for_a_pause() {
        let mut governor = fullscreen_rule(PerformanceType::Close, ActionScope::AllMonitors);
        let all = ids(&["A"]);
        assert!(!governor.closes("NEW"));
        for _ in 0..TRIGGER_SAMPLES {
            governor.evaluate(&covering(&["A"]), &all, true);
        }

        assert!(!governor.pauses("A"));
        assert!(governor.closes("A") && governor.closes("NEW"));
        for _ in 0..RECOVER_SAMPLES - 1 {
            assert!(governor.evaluate(&Signals::default(), &all, true).is_empty());
        }
        assert_eq!(
            governor.evaluate(&Signals::default(), &all, true),
            acts(&[("A", RuleAction::Respawn)])
        );
    }

    /// The rules of `condition` alone with `action`, the counter on, with fixed thresholds.
    fn only(condition: RuleCondition, action: PerformanceType) -> RuleSet {
        let mut rules = RuleSet::from_settings(&quiet());
        rules.actions[condition as usize] = action;
        rules.memory_usage = 50;
        rules.processor_usage = 70;
        rules.graphic_usage = 70;
        rules.battery_usage = 50;
        rules.ping_value = 100;
        rules.upload_value = 800;
        rules.upload_bytes = 800.0 * 1024.0;
        rules.download_value = 10;
        rules.download_bytes = 10.0 * 1024.0 * 1024.0;
        rules
    }

    fn power(on_ac: bool, percent: u8, saver_on: bool) -> Option<PowerSample> {
        Some(PowerSample {
            has_battery: true,
            on_ac,
            percent: Some(percent),
            saver_on,
        })
    }

    fn network(ping_ms: Option<u64>, upload_bps: f64, download_bps: f64) -> Option<NetworkSample> {
        Some(NetworkSample {
            ping_ms,
            upload_bps,
            download_bps,
        })
    }

    /// For every condition: the signals that make it hold and the signals that clear it.
    fn table() -> Vec<(RuleCondition, Signals, Signals)> {
        let on = Signals::default;
        vec![
            (RuleCondition::Lock, Signals { locked: true, ..on() }, on()),
            (
                RuleCondition::Focus,
                Signals {
                    desktop_focused: false,
                    ..on()
                },
                on(),
            ),
            (RuleCondition::Sleep, Signals { asleep: true, ..on() }, on()),
            (
                RuleCondition::Memory,
                Signals {
                    memory_load: Some(60.0),
                    ..on()
                },
                Signals {
                    memory_load: Some(10.0),
                    ..on()
                },
            ),
            (
                RuleCondition::Remote,
                Signals {
                    remote_session: true,
                    ..on()
                },
                on(),
            ),
            (
                RuleCondition::Battery,
                Signals {
                    power: power(false, 40, false),
                    ..on()
                },
                Signals {
                    power: power(true, 40, false),
                    ..on()
                },
            ),
            (
                RuleCondition::Console,
                Signals {
                    console_connected: false,
                    ..on()
                },
                on(),
            ),
            (
                RuleCondition::Graphic,
                Signals {
                    gpu_load: Some(80.0),
                    ..on()
                },
                Signals {
                    gpu_load: Some(10.0),
                    ..on()
                },
            ),
            (
                RuleCondition::Network,
                Signals {
                    network: network(Some(150), 0.0, 0.0),
                    ..on()
                },
                Signals {
                    network: network(Some(20), 0.0, 0.0),
                    ..on()
                },
            ),
            (
                RuleCondition::Session,
                Signals {
                    logged_on: false,
                    ..on()
                },
                on(),
            ),
            (
                RuleCondition::Virtual,
                Signals {
                    virtual_app: true,
                    ..on()
                },
                on(),
            ),
            (
                RuleCondition::Processor,
                Signals {
                    cpu_load: Some(80.0),
                    ..on()
                },
                Signals {
                    cpu_load: Some(10.0),
                    ..on()
                },
            ),
            (RuleCondition::FullScreen, covering(&["A", "B"]), on()),
            (
                RuleCondition::ScreenSaver,
                Signals {
                    screen_saver: true,
                    ..on()
                },
                on(),
            ),
            (
                RuleCondition::BatterySaver,
                Signals {
                    power: power(false, 90, true),
                    ..on()
                },
                Signals {
                    power: power(false, 90, false),
                    ..on()
                },
            ),
        ]
    }

    /// Evaluates `signals` until the governor acts, as the service does: events on their own, polls on the tick.
    fn run_until_it_acts(governor: &mut Governor, signals: &Signals, all: &[String]) -> Vec<(String, RuleAction)> {
        for _ in 0..TRIGGER_SAMPLES {
            let acted = governor.evaluate(signals, all, true);
            if !acted.is_empty() {
                return acted;
            }
        }
        Vec::new()
    }

    #[test]
    fn the_table_names_every_condition_once_in_the_legacy_order() {
        let table = table();

        assert_eq!(table.len(), RuleCondition::ORDER.len());
        let names: Vec<RuleCondition> = table.iter().map(|(condition, ..)| *condition).collect();
        assert_eq!(names, RuleCondition::ORDER);
    }

    #[test]
    fn every_condition_with_close_and_with_pause_triggers_acts_recovers_and_undoes() {
        let all = ids(&["A", "B"]);
        for (condition, holding, clear) in table() {
            for (action, doing, undoing) in [
                (PerformanceType::Pause, RuleAction::Pause, RuleAction::Resume),
                (PerformanceType::Close, RuleAction::Close, RuleAction::Respawn),
            ] {
                let mut governor = Governor::new(only(condition, action));
                let (trigger, recover) = if condition.is_immediate() {
                    (1, 1)
                } else {
                    (TRIGGER_SAMPLES, RECOVER_SAMPLES)
                };
                let label = format!("{condition:?} {action:?}");

                for _ in 0..trigger - 1 {
                    assert!(governor.evaluate(&holding, &all, true).is_empty(), "{label}");
                }
                let acted = governor.evaluate(&holding, &all, true);
                assert_eq!(
                    acted,
                    acts(&[("A", doing), ("B", doing)]),
                    "{label} acts on every monitor after {trigger} samples"
                );
                assert_eq!(governor.state(), Some((condition, action)), "{label}");
                for _ in 0..recover - 1 {
                    assert!(governor.evaluate(&clear, &all, true).is_empty(), "{label}");
                }
                assert_eq!(
                    governor.evaluate(&clear, &all, true),
                    acts(&[("A", undoing), ("B", undoing)]),
                    "{label} undoes it after {recover} samples"
                );
                assert_eq!(governor.state(), None, "{label}");
            }
        }
    }

    #[test]
    fn nothing_happening_triggers_nothing() {
        let all = ids(&["A"]);
        let mut every = only(RuleCondition::Lock, PerformanceType::Close);
        for condition in RuleCondition::ORDER {
            every.actions[condition as usize] = PerformanceType::Close;
        }
        let mut governor = Governor::new(every);

        for _ in 0..20 {
            assert!(governor.evaluate(&Signals::default(), &all, true).is_empty());
        }
        assert_eq!(governor.state(), None);
    }

    #[test]
    fn two_conditions_completing_together_the_earlier_in_the_legacy_order_wins() {
        let all = ids(&["A"]);
        let mut rules = only(RuleCondition::Memory, PerformanceType::Pause);
        rules.actions[RuleCondition::Processor as usize] = PerformanceType::Close;
        rules.actions[RuleCondition::Battery as usize] = PerformanceType::Close;
        let signals = Signals {
            memory_load: Some(90.0),
            cpu_load: Some(90.0),
            power: power(false, 10, false),
            ..Signals::default()
        };
        for _ in 0..10 {
            let mut governor = Governor::new(rules.clone());

            run_until_it_acts(&mut governor, &signals, &all);

            assert_eq!(
                governor.state(),
                Some((RuleCondition::Memory, PerformanceType::Pause)),
                "Memory comes before Battery and Processor"
            );
        }
    }

    #[test]
    fn a_condition_still_counting_does_not_hold_back_a_later_one_that_completed() {
        let all = ids(&["A"]);
        let mut rules = only(RuleCondition::Memory, PerformanceType::Pause);
        rules.actions[RuleCondition::Processor as usize] = PerformanceType::Close;
        let mut governor = Governor::new(rules);
        // Processor counts first; Memory starts two samples later and is still counting when Processor completes.
        let cpu = Signals {
            cpu_load: Some(90.0),
            ..Signals::default()
        };
        let both = Signals {
            cpu_load: Some(90.0),
            memory_load: Some(90.0),
            ..Signals::default()
        };
        governor.evaluate(&cpu, &all, true);
        governor.evaluate(&cpu, &all, true);
        for _ in 0..2 {
            assert!(governor.evaluate(&both, &all, true).is_empty());
        }

        let acted = governor.evaluate(&both, &all, true);

        assert_eq!(acted, acts(&[("A", RuleAction::Close)]));
        assert_eq!(
            governor.state(),
            Some((RuleCondition::Processor, PerformanceType::Close)),
            "Memory is still one sample short"
        );
    }

    #[test]
    fn an_event_acts_at_once_while_a_polled_condition_is_still_counting() {
        let all = ids(&["A"]);
        let mut rules = only(RuleCondition::Focus, PerformanceType::Pause);
        rules.actions[RuleCondition::Sleep as usize] = PerformanceType::Close;
        let mut governor = Governor::new(rules);
        let unfocused = Signals {
            desktop_focused: false,
            ..Signals::default()
        };
        governor.evaluate(&unfocused, &all, true);
        governor.evaluate(&unfocused, &all, true);

        let acted = governor.evaluate(
            &Signals {
                asleep: true,
                ..unfocused
            },
            &all,
            false,
        );

        assert_eq!(acted, acts(&[("A", RuleAction::Close)]));
        assert_eq!(governor.state(), Some((RuleCondition::Sleep, PerformanceType::Close)));
    }

    #[test]
    fn while_a_condition_is_active_another_one_changes_nothing() {
        let all = ids(&["A"]);
        let mut rules = only(RuleCondition::Memory, PerformanceType::Pause);
        rules.actions[RuleCondition::Lock as usize] = PerformanceType::Close;
        let mut governor = Governor::new(rules);
        run_until_it_acts(&mut governor, &memory(90.0), &all);
        assert_eq!(governor.state(), Some((RuleCondition::Memory, PerformanceType::Pause)));

        let locked = Signals {
            locked: true,
            memory_load: Some(90.0),
            ..Signals::default()
        };
        assert!(governor.evaluate(&locked, &all, false).is_empty());
        assert!(governor.evaluate(&locked, &all, true).is_empty());

        assert_eq!(governor.state(), Some((RuleCondition::Memory, PerformanceType::Pause)));
        // After the recovery the lock, still there, acts.
        let still_locked = Signals {
            locked: true,
            memory_load: Some(10.0),
            ..Signals::default()
        };
        for _ in 0..RECOVER_SAMPLES - 1 {
            governor.evaluate(&still_locked, &all, true);
        }
        assert_eq!(
            governor.evaluate(&still_locked, &all, true),
            acts(&[("A", RuleAction::Resume)])
        );
        assert_eq!(
            governor.evaluate(&still_locked, &all, true),
            acts(&[("A", RuleAction::Close)])
        );
    }

    #[test]
    fn an_active_condition_whose_action_became_resume_recovers_after_its_recovery_samples() {
        let all = ids(&["A"]);
        let mut governor = Governor::new(only(RuleCondition::Memory, PerformanceType::Pause));
        run_until_it_acts(&mut governor, &memory(90.0), &all);

        governor.reconfigure(only(RuleCondition::Memory, PerformanceType::Resume));

        for _ in 0..RECOVER_SAMPLES - 1 {
            assert!(governor.evaluate(&memory(90.0), &all, true).is_empty());
            assert!(governor.state().is_some());
        }
        assert_eq!(
            governor.evaluate(&memory(90.0), &all, true),
            acts(&[("A", RuleAction::Resume)])
        );
        assert_eq!(governor.state(), None);
        for _ in 0..10 {
            assert!(
                governor.evaluate(&memory(90.0), &all, true).is_empty(),
                "a Resume rule never acts"
            );
        }
    }

    #[test]
    fn an_active_condition_whose_action_changed_between_close_and_pause_is_undone_the_way_it_was_done() {
        let all = ids(&["A", "B"]);
        let mut governor = Governor::new(only(RuleCondition::Memory, PerformanceType::Close));
        run_until_it_acts(&mut governor, &memory(90.0), &all);

        governor.reconfigure(only(RuleCondition::Memory, PerformanceType::Pause));

        assert_eq!(governor.state(), Some((RuleCondition::Memory, PerformanceType::Close)));
        assert!(
            governor.closes("A"),
            "the wallpaper stays closed until the rule recovers"
        );
        for _ in 0..RECOVER_SAMPLES - 1 {
            assert!(governor.evaluate(&memory(10.0), &all, true).is_empty());
        }
        assert_eq!(
            governor.evaluate(&memory(10.0), &all, true),
            acts(&[("A", RuleAction::Respawn), ("B", RuleAction::Respawn)])
        );
        assert_eq!(governor.state(), None);
    }

    #[test]
    fn a_new_action_applies_to_the_next_trigger() {
        let all = ids(&["A"]);
        let mut governor = Governor::new(only(RuleCondition::Memory, PerformanceType::Pause));
        run_until_it_acts(&mut governor, &memory(90.0), &all);
        governor.reconfigure(only(RuleCondition::Memory, PerformanceType::Resume));
        for _ in 0..RECOVER_SAMPLES {
            governor.evaluate(&memory(90.0), &all, true);
        }
        assert_eq!(governor.state(), None);

        governor.reconfigure(only(RuleCondition::Memory, PerformanceType::Close));

        assert_eq!(
            run_until_it_acts(&mut governor, &memory(90.0), &all),
            acts(&[("A", RuleAction::Close)])
        );
        assert_eq!(governor.state(), Some((RuleCondition::Memory, PerformanceType::Close)));
    }

    #[test]
    fn releasing_a_paused_rule_resumes_at_once_and_a_closed_one_comes_back() {
        let all = ids(&["A", "B"]);
        let mut paused = Governor::new(only(RuleCondition::Memory, PerformanceType::Pause));
        run_until_it_acts(&mut paused, &memory(90.0), &all);

        assert_eq!(
            paused.release(&all),
            acts(&[("A", RuleAction::Resume), ("B", RuleAction::Resume)])
        );
        assert_eq!(paused.state(), None);
        assert!(!paused.pauses("A"));

        let mut closed = Governor::new(only(RuleCondition::Memory, PerformanceType::Close));
        run_until_it_acts(&mut closed, &memory(90.0), &all);

        assert_eq!(
            closed.release(&all),
            acts(&[("A", RuleAction::Respawn), ("B", RuleAction::Respawn)])
        );
        assert_eq!(closed.state(), None);
        assert!(!closed.closes("A"));
    }

    #[test]
    fn releasing_without_an_active_rule_does_nothing_and_a_released_governor_counts_again_from_zero() {
        let all = ids(&["A"]);
        let mut governor = Governor::new(only(RuleCondition::Memory, PerformanceType::Pause));
        assert!(governor.release(&all).is_empty());
        for _ in 0..TRIGGER_SAMPLES - 1 {
            governor.evaluate(&memory(90.0), &all, true);
        }

        assert!(governor.release(&all).is_empty());

        for _ in 0..TRIGGER_SAMPLES - 1 {
            assert!(
                governor.evaluate(&memory(90.0), &all, true).is_empty(),
                "the counts started over after the release"
            );
        }
        assert!(!governor.evaluate(&memory(90.0), &all, true).is_empty());
    }

    #[test]
    fn immediate_conditions_act_without_a_poll_and_polled_ones_wait_for_it() {
        let all = ids(&["A"]);
        let mut locks = Governor::new(only(RuleCondition::Lock, PerformanceType::Close));
        let locked = Signals {
            locked: true,
            ..Signals::default()
        };
        assert_eq!(locks.evaluate(&locked, &all, false), acts(&[("A", RuleAction::Close)]));
        assert_eq!(
            locks.evaluate(&Signals::default(), &all, false),
            acts(&[("A", RuleAction::Respawn)])
        );

        let mut memory_rule = Governor::new(only(RuleCondition::Memory, PerformanceType::Pause));
        for _ in 0..20 {
            assert!(memory_rule.evaluate(&memory(90.0), &all, false).is_empty());
        }
        assert_eq!(memory_rule.state(), None, "an event evaluation does not count polls");
    }

    #[test]
    fn the_needs_of_the_maintainers_rules_are_session_and_power_events_and_a_timer_only_for_the_screen_saver() {
        let rules = RuleSet::from_settings(&Backgroundog {
            performance_counter: true,
            lock_performance: PerformanceType::Close,
            sleep_performance: PerformanceType::Close,
            console_performance: PerformanceType::Close,
            session_performance: PerformanceType::Close,
            screen_saver_performance: PerformanceType::Pause,
            focus_performance: PerformanceType::Resume,
            memory_performance: PerformanceType::Resume,
            remote_performance: PerformanceType::Resume,
            battery_performance: PerformanceType::Resume,
            graphic_performance: PerformanceType::Resume,
            network_performance: PerformanceType::Resume,
            virtual_performance: PerformanceType::Resume,
            processor_performance: PerformanceType::Resume,
            fullscreen: PerformanceType::Resume,
            battery_saver_performance: PerformanceType::Resume,
            ..Backgroundog::default()
        });

        assert_eq!(
            rules.needs(),
            Needs {
                session: true,
                power: true,
                polled: vec![RuleCondition::ScreenSaver],
            }
        );
        assert!(rules.needs().timer());
    }

    #[test]
    fn event_only_rules_need_no_timer_and_a_power_rule_needs_no_session_notification() {
        let events = Governor::new(RuleSet::from_settings(&Backgroundog {
            lock_performance: PerformanceType::Pause,
            sleep_performance: PerformanceType::Resume,
            ..quiet()
        }));
        let needs = events.rules.needs();
        assert!(needs.session && !needs.power && !needs.timer(), "{needs:?}");

        let sleep = only(RuleCondition::Sleep, PerformanceType::Close).needs();
        assert!(!sleep.session && sleep.power && !sleep.timer(), "{sleep:?}");

        assert_eq!(
            only(RuleCondition::Lock, PerformanceType::Resume).needs(),
            Needs {
                session: false,
                power: false,
                polled: Vec::new(),
            },
            "a Resume rule needs nothing"
        );
    }

    #[test]
    fn a_remote_rule_needs_the_session_events_and_the_tick_and_every_polled_condition_needs_the_tick() {
        let remote = only(RuleCondition::Remote, PerformanceType::Pause).needs();
        assert!(remote.session && !remote.power);
        assert_eq!(remote.polled, vec![RuleCondition::Remote]);

        for condition in RuleCondition::ORDER {
            let needs = only(condition, PerformanceType::Pause).needs();
            let by_event = matches!(
                condition,
                RuleCondition::Lock | RuleCondition::Sleep | RuleCondition::Console | RuleCondition::Session
            );
            assert_eq!(needs.timer(), !by_event, "{condition:?}");
        }
    }

    #[test]
    fn a_counter_that_is_off_needs_nothing() {
        let mut settings = Backgroundog {
            lock_performance: PerformanceType::Close,
            ..quiet()
        };
        settings.performance_counter = false;

        assert_eq!(
            RuleSet::from_settings(&settings).needs(),
            Needs {
                session: false,
                power: false,
                polled: Vec::new(),
            }
        );
    }

    #[test]
    fn the_desktop_has_the_focus_for_the_desktop_classes_and_when_no_window_is_in_front() {
        assert!(desktop_has_focus(None));
        assert!(desktop_has_focus(Some("Progman")));
        assert!(desktop_has_focus(Some("WorkerW")));
        assert!(desktop_has_focus(Some("SHELLDLL_DefView")));
        assert!(
            !desktop_has_focus(Some("Shell_TrayWnd")),
            "the taskbar is another window"
        );
        assert!(!desktop_has_focus(Some("Chrome_WidgetWin_1")));
    }

    #[test]
    fn a_focus_rule_pauses_on_the_fifth_poll_away_from_the_desktop_and_resumes_on_the_third_back() {
        let all = ids(&["A"]);
        let mut governor = Governor::new(only(RuleCondition::Focus, PerformanceType::Pause));
        let away = Signals {
            desktop_focused: false,
            ..Signals::default()
        };

        for poll in 1..=4 {
            assert!(governor.evaluate(&away, &all, true).is_empty(), "poll {poll}");
        }
        assert_eq!(governor.evaluate(&away, &all, true), acts(&[("A", RuleAction::Pause)]));
        assert_eq!(governor.state(), Some((RuleCondition::Focus, PerformanceType::Pause)));

        let back = Signals::default();
        assert!(governor.evaluate(&back, &all, true).is_empty());
        assert!(governor.evaluate(&back, &all, true).is_empty());
        assert_eq!(governor.evaluate(&back, &all, true), acts(&[("A", RuleAction::Resume)]));
        assert_eq!(governor.state(), None);
    }

    #[test]
    fn a_focus_rule_is_not_moved_by_an_event_evaluation() {
        let all = ids(&["A"]);
        let mut governor = Governor::new(only(RuleCondition::Focus, PerformanceType::Pause));
        let away = Signals {
            desktop_focused: false,
            ..Signals::default()
        };

        for _ in 0..20 {
            assert!(governor.evaluate(&away, &all, false).is_empty());
        }
        assert_eq!(governor.state(), None);
    }

    #[test]
    fn the_screen_saver_acts_on_the_first_poll_that_reports_it_and_recovers_on_the_first_that_does_not() {
        let all = ids(&["A"]);
        let mut governor = Governor::new(only(RuleCondition::ScreenSaver, PerformanceType::Pause));
        let running = Signals {
            screen_saver: true,
            ..Signals::default()
        };

        assert_eq!(
            governor.evaluate(&running, &all, true),
            acts(&[("A", RuleAction::Pause)])
        );
        assert_eq!(
            governor.evaluate(&Signals::default(), &all, true),
            acts(&[("A", RuleAction::Resume)])
        );
        assert_eq!(governor.state(), None);
    }

    #[test]
    fn the_lock_sleep_user_switch_and_log_out_events_act_at_once_in_the_legacy_order() {
        let all = ids(&["A"]);
        for (condition, signals) in [
            (
                RuleCondition::Lock,
                Signals {
                    locked: true,
                    ..Signals::default()
                },
            ),
            (
                RuleCondition::Sleep,
                Signals {
                    asleep: true,
                    ..Signals::default()
                },
            ),
            (
                RuleCondition::Console,
                Signals {
                    console_connected: false,
                    ..Signals::default()
                },
            ),
            (
                RuleCondition::Session,
                Signals {
                    logged_on: false,
                    ..Signals::default()
                },
            ),
        ] {
            let mut governor = Governor::new(only(condition, PerformanceType::Close));
            assert_eq!(
                governor.evaluate(&signals, &all, false),
                acts(&[("A", RuleAction::Close)]),
                "{condition:?}"
            );
            assert_eq!(
                governor.evaluate(&Signals::default(), &all, false),
                acts(&[("A", RuleAction::Respawn)]),
                "{condition:?}"
            );
        }
    }

    /// The lock and sleep rules, both Close.
    fn lock_and_sleep() -> Governor {
        let mut rules = only(RuleCondition::Lock, PerformanceType::Close);
        rules.actions[RuleCondition::Sleep as usize] = PerformanceType::Close;
        Governor::new(rules)
    }

    fn session(locked: bool, asleep: bool) -> Signals {
        Signals {
            locked,
            asleep,
            ..Signals::default()
        }
    }

    #[test]
    fn a_wake_before_the_unlock_keeps_the_lock_rule() {
        let all = ids(&["A"]);
        let mut governor = lock_and_sleep();

        assert_eq!(
            governor.evaluate(&session(true, false), &all, false),
            acts(&[("A", RuleAction::Close)])
        );
        assert!(governor.evaluate(&session(true, true), &all, false).is_empty());
        assert!(
            governor.evaluate(&session(true, false), &all, false).is_empty(),
            "the wake"
        );
        assert_eq!(governor.state(), Some((RuleCondition::Lock, PerformanceType::Close)));
        assert_eq!(
            governor.evaluate(&session(false, false), &all, false),
            acts(&[("A", RuleAction::Respawn)])
        );
        assert_eq!(governor.state(), None);
    }

    #[test]
    fn sleep_and_lock_together_act_once() {
        let all = ids(&["A"]);

        // Both are known at one evaluation: the earlier condition in the legacy order acts, once.
        let mut together = lock_and_sleep();
        assert_eq!(
            together.evaluate(&session(true, true), &all, false),
            acts(&[("A", RuleAction::Close)])
        );
        assert_eq!(together.state(), Some((RuleCondition::Lock, PerformanceType::Close)));
        assert!(together.evaluate(&session(true, true), &all, true).is_empty());

        // The sleep is announced first and the lock right after it: nothing is done a second time.
        let mut after_each_other = lock_and_sleep();
        assert_eq!(
            after_each_other.evaluate(&session(false, true), &all, false),
            acts(&[("A", RuleAction::Close)])
        );
        assert!(after_each_other.evaluate(&session(true, true), &all, false).is_empty());
        assert_eq!(
            after_each_other.state(),
            Some((RuleCondition::Sleep, PerformanceType::Close))
        );
    }

    #[test]
    fn a_lock_while_another_rule_holds_changes_nothing() {
        let all = ids(&["A"]);
        let mut rules = only(RuleCondition::Memory, PerformanceType::Pause);
        rules.actions[RuleCondition::Lock as usize] = PerformanceType::Close;
        let mut governor = Governor::new(rules);
        assert_eq!(
            run_until_it_acts(&mut governor, &memory(60.0), &all),
            acts(&[("A", RuleAction::Pause)])
        );

        let locked = Signals {
            locked: true,
            ..memory(60.0)
        };
        assert!(governor.evaluate(&locked, &all, false).is_empty());
        assert!(governor.evaluate(&locked, &all, true).is_empty());
        assert_eq!(governor.state(), Some((RuleCondition::Memory, PerformanceType::Pause)));
    }

    #[test]
    fn processor_and_graphics_loads_trigger_at_their_threshold_and_recover_below_it() {
        let all = ids(&["A"]);
        for condition in [RuleCondition::Processor, RuleCondition::Graphic] {
            let load = |value: f32| match condition {
                RuleCondition::Processor => Signals {
                    cpu_load: Some(value),
                    ..Signals::default()
                },
                _ => Signals {
                    gpu_load: Some(value),
                    ..Signals::default()
                },
            };
            let mut governor = Governor::new(only(condition, PerformanceType::Pause));
            for _ in 0..TRIGGER_SAMPLES {
                governor.evaluate(&load(69.9), &all, true);
            }
            assert_eq!(governor.state(), None, "{condition:?} below 70");
            for _ in 0..TRIGGER_SAMPLES {
                governor.evaluate(&load(70.0), &all, true);
            }
            assert!(governor.state().is_some(), "{condition:?} exactly at 70 triggers");
            for _ in 0..RECOVER_SAMPLES {
                governor.evaluate(&load(70.0), &all, true);
            }
            assert!(governor.state().is_some(), "{condition:?} at 70 does not recover");
            for _ in 0..RECOVER_SAMPLES {
                governor.evaluate(&load(69.0), &all, true);
            }
            assert_eq!(governor.state(), None, "{condition:?} below 70 recovers");

            let mut zero = only(condition, PerformanceType::Pause);
            zero.processor_usage = 0;
            zero.graphic_usage = 0;
            let mut governor = Governor::new(zero);
            for _ in 0..20 {
                governor.evaluate(&load(100.0), &all, true);
            }
            assert_eq!(
                governor.state(),
                None,
                "{condition:?} with a threshold of 0 never triggers"
            );
        }
    }

    #[test]
    fn remote_holds_for_a_session_or_a_tool_and_battery_needs_a_battery_off_the_charger_below_the_limit() {
        let all = ids(&["A"]);
        let mut remote = Governor::new(only(RuleCondition::Remote, PerformanceType::Pause));
        let tool = Signals {
            remote_tool: true,
            ..Signals::default()
        };
        assert!(
            !run_until_it_acts(&mut remote, &tool, &all).is_empty(),
            "a remote-control tool counts"
        );

        for (sample, triggers) in [
            (power(false, 50, false), true),
            (power(false, 51, false), false),
            (power(true, 10, false), false),
            (
                Some(PowerSample {
                    has_battery: false,
                    on_ac: true,
                    percent: None,
                    saver_on: false,
                }),
                false,
            ),
        ] {
            let mut battery = Governor::new(only(RuleCondition::Battery, PerformanceType::Pause));
            let signals = Signals {
                power: sample,
                ..Signals::default()
            };
            assert_eq!(
                !run_until_it_acts(&mut battery, &signals, &all).is_empty(),
                triggers,
                "{sample:?}"
            );
        }
        let mut saver = Governor::new(only(RuleCondition::BatterySaver, PerformanceType::Pause));
        let no_battery = Signals {
            power: Some(PowerSample {
                has_battery: false,
                on_ac: true,
                percent: None,
                saver_on: true,
            }),
            ..Signals::default()
        };
        assert!(
            run_until_it_acts(&mut saver, &no_battery, &all).is_empty(),
            "battery saver needs a battery"
        );
    }

    #[test]
    fn battery_saver_acts_with_a_battery_on_the_charger_and_off_it() {
        let all = ids(&["A"]);
        // As the legacy rule: a battery and the saver on, whatever the charger (the Windows 11 Energy Saver can be on
        // while plugged in).
        for (sample, triggers) in [
            (power(true, 100, true), true),
            (power(false, 60, true), true),
            (power(true, 100, false), false),
            (power(false, 60, false), false),
        ] {
            let mut saver = Governor::new(only(RuleCondition::BatterySaver, PerformanceType::Pause));
            let signals = Signals {
                power: sample,
                ..Signals::default()
            };
            assert_eq!(
                !run_until_it_acts(&mut saver, &signals, &all).is_empty(),
                triggers,
                "{sample:?}"
            );
        }
    }

    #[test]
    fn a_network_sub_check_at_exactly_its_threshold_triggers_and_one_below_does_not() {
        let all = ids(&["A"]);
        // Ping 100 ms, upload 800 KB/s and download 10 MB/s are the thresholds of `only`.
        for (at, below) in [
            (network(Some(100), 0.0, 0.0), network(Some(99), 0.0, 0.0)),
            (
                network(None, 800.0 * 1024.0, 0.0),
                network(None, 800.0 * 1024.0 - 1.0, 0.0),
            ),
            (
                network(None, 0.0, 10.0 * 1024.0 * 1024.0),
                network(None, 0.0, 10.0 * 1024.0 * 1024.0 - 1.0),
            ),
        ] {
            let mut governor = Governor::new(only(RuleCondition::Network, PerformanceType::Pause));
            let signals = Signals {
                network: at,
                ..Signals::default()
            };
            assert!(
                !run_until_it_acts(&mut governor, &signals, &all).is_empty(),
                "{at:?} triggers"
            );
            let mut governor = Governor::new(only(RuleCondition::Network, PerformanceType::Pause));
            let signals = Signals {
                network: below,
                ..Signals::default()
            };
            assert!(
                run_until_it_acts(&mut governor, &signals, &all).is_empty(),
                "{below:?} does not"
            );
        }
    }

    #[test]
    fn a_network_sub_check_counts_only_when_its_threshold_is_above_zero() {
        let all = ids(&["A"]);
        let mut rules = only(RuleCondition::Network, PerformanceType::Pause);
        rules.ping_value = 0;
        let slow_ping = Signals {
            network: network(Some(5000), 0.0, 0.0),
            ..Signals::default()
        };
        let mut governor = Governor::new(rules.clone());
        assert!(
            run_until_it_acts(&mut governor, &slow_ping, &all).is_empty(),
            "PingValue 0 with a slow ping does not trigger"
        );

        let fast_upload = Signals {
            network: network(Some(5000), 900.0 * 1024.0, 0.0),
            ..Signals::default()
        };
        assert!(
            !run_until_it_acts(&mut governor, &fast_upload, &all).is_empty(),
            "the upload check works although the ping check is off"
        );

        rules.upload_value = 0;
        rules.download_value = 0;
        let mut governor = Governor::new(rules);
        let everything = Signals {
            network: network(Some(5000), 1e12, 1e12),
            ..Signals::default()
        };
        assert!(
            run_until_it_acts(&mut governor, &everything, &all).is_empty(),
            "every threshold 0 never triggers"
        );
    }

    #[test]
    fn the_network_triggering_sub_check_is_remembered_and_only_it_recovers() {
        let all = ids(&["A"]);
        let mut governor = Governor::new(only(RuleCondition::Network, PerformanceType::Pause));
        // Ping is slow and upload is fast: ping comes first and is the one remembered.
        let both = Signals {
            network: network(Some(300), 900.0 * 1024.0, 0.0),
            ..Signals::default()
        };
        run_until_it_acts(&mut governor, &both, &all);
        assert!(governor.state().is_some());

        // The ping is fine again, the upload is still fast: the remembered ping check recovers.
        let ping_fine = Signals {
            network: network(Some(20), 900.0 * 1024.0, 0.0),
            ..Signals::default()
        };
        for _ in 0..RECOVER_SAMPLES - 1 {
            assert!(governor.evaluate(&ping_fine, &all, true).is_empty());
        }
        assert_eq!(
            governor.evaluate(&ping_fine, &all, true),
            acts(&[("A", RuleAction::Resume)])
        );

        // An upload trigger is not recovered by a fine ping.
        let upload_only = Signals {
            network: network(Some(20), 900.0 * 1024.0, 0.0),
            ..Signals::default()
        };
        run_until_it_acts(&mut governor, &upload_only, &all);
        assert!(governor.state().is_some());
        for _ in 0..10 {
            governor.evaluate(&upload_only, &all, true);
        }
        assert!(governor.state().is_some(), "the upload is still above its limit");
        let upload_fine = Signals {
            network: network(Some(5000), 1.0, 0.0),
            ..Signals::default()
        };
        for _ in 0..RECOVER_SAMPLES {
            governor.evaluate(&upload_fine, &all, true);
        }
        assert_eq!(governor.state(), None, "only the remembered upload check decides");
    }

    #[test]
    fn no_foreground_window_is_the_desktop_and_a_bundle_id_is_not() {
        assert!(desktop_has_focus(None));
        for bundle_id in ["com.apple.finder", "com.apple.Safari", ""] {
            assert!(!desktop_has_focus(Some(bundle_id)), "{bundle_id}");
        }
    }

    #[test]
    fn storage_sizes_follow_the_legacy_units_in_base_1024() {
        assert_eq!(storage_bytes(800, "Kilobyte"), 819_200.0);
        assert_eq!(storage_bytes(10, "Megabyte"), 10_485_760.0);
        assert_eq!(storage_bytes(8, "Bit"), 1.0);
        assert_eq!(storage_bytes(3, "Byte"), 3.0);
        assert_eq!(storage_bytes(1, "Gigabyte"), 1_073_741_824.0);
        assert!(storage_bytes(99_999_999, "Yottabyte").is_finite());
        assert!(storage_bytes(99_999_999, "Yottabyte") > storage_bytes(99_999_999, "Zetabyte"));
        assert_eq!(storage_bytes(5, "Parsec"), 5.0, "an unknown unit counts as bytes");
    }
}
