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

    /// Whether any condition is evaluated; with none, no governor and no timer exist (D-008).
    pub fn armed(&self) -> bool {
        RuleCondition::ORDER
            .into_iter()
            .any(|condition| self.is_armed(condition))
    }
}

/// What the service read this evaluation. Only the signals of armed conditions are read (D-24); the default is
/// nothing happening.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Signals {
    /// The memory load in percent, `None` when it could not be read.
    pub memory_load: Option<f32>,
    /// The ids of the monitors a fullscreen window covers now.
    pub fullscreen: Vec<String>,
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
}

impl Governor {
    /// A governor with nothing active.
    pub fn new(rules: RuleSet) -> Self {
        Self {
            rules,
            debounces: RuleCondition::ORDER.into_iter().map(debounce_of).collect(),
            active: None,
        }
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
        plan_action(active.action, active.scope, false, &active.acted, all)
    }

    /// Whether `condition` holds in `signals`; `None` when its signal was not read, which neither triggers nor recovers.
    fn holds(&self, condition: RuleCondition, signals: &Signals) -> Option<bool> {
        match condition {
            RuleCondition::Memory => {
                let load = signals.memory_load?;
                let limit = self.rules.memory_usage;
                Some(limit > 0 && load >= f32::from(limit))
            }
            RuleCondition::FullScreen => Some(!signals.fullscreen.is_empty()),
            _ => None,
        }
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
}
