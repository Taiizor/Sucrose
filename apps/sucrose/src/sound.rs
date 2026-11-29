//! The sound rules (PLAY-02..04, D-008): the volume a wallpaper plays at while the user's rules allow sound.
//!
//! The global volume is the Engine Volume; "Play sound only when focused on the desktop" silences it while another window is in
//! front, and "Play sound only when all applications are silent" silences it while another application's audio session
//! plays. Either rule silences and the volume comes back when neither does. A [`SoundModule`] exists only while one of the
//! rules is on: the desktop rule is a one second loop timer, the others-silent rule a thread of its own that scans the audio
//! sessions every `VolumeSilentSensitivity` seconds and tells the main thread only when its answer changes.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use crossbeam_channel::{RecvTimeoutError, Sender, bounded};

use crate::{
    governor::desktop_has_focus,
    modules::{module_off, start_module},
    topology::TimerCommand,
};

/// The loop timer of the desktop rule (1 to 8 are taken by the topology debounce, the performance governor, the memory
/// report, Close Applications, the library move, the developer tools and the property writes).
pub const SOUND_TIMER: u32 = 9;

/// How often the foreground window is looked at while the desktop rule is on: the first poll after a focus change, with no
/// debounce, as in the legacy app.
pub const DESKTOP_POLL_MS: u32 = 1000;

/// The shortest and the longest scan period of the others-silent rule, in seconds.
const MIN_SECONDS: u8 = 1;
const MAX_SECONDS: u8 = 10;

/// The module's name in the log.
const MODULE: &str = "sound";

/// Which of the two sound rules are on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SoundRules {
    /// Play sound only while the desktop is the foreground window (`VolumeDesktop`).
    pub desktop: bool,
    /// Play sound only while no other application plays sound (`VolumeSilent`).
    pub silent: bool,
}

impl SoundRules {
    /// The rules of the Engine section.
    pub fn from_engine(engine: &sucrose_config::model::Engine) -> Self {
        Self {
            desktop: engine.volume_desktop,
            silent: engine.volume_silent,
        }
    }

    /// Whether any rule is on; with none no module exists.
    pub fn any(self) -> bool {
        self.desktop || self.silent
    }
}

/// Why the wallpapers are silent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Silence {
    /// Another window is in front of the desktop.
    Desktop,
    /// Another application plays sound.
    Others,
}

impl Silence {
    /// The word the log shows.
    pub fn reason(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Others => "silent",
        }
    }
}

/// What silences the wallpapers now, if anything: the desktop rule when it is on and the desktop is not in front, the
/// others-silent rule when it is on and another application plays. When both apply the answer is the desktop rule, the
/// outcome (silence) is the same either way and does not depend on the order the rules are looked at.
pub fn silence(rules: SoundRules, desktop_focused: bool, others_playing: bool) -> Option<Silence> {
    if rules.desktop && !desktop_focused {
        Some(Silence::Desktop)
    } else if rules.silent && others_playing {
        Some(Silence::Others)
    } else {
        None
    }
}

/// The volume the wallpapers play at: `volume` (0..=100, held to 100) unless a rule silences them, then exactly 0.
pub fn effective_volume(volume: u8, rules: SoundRules, desktop_focused: bool, others_playing: bool) -> u8 {
    heard_volume(volume, silence(rules, desktop_focused, others_playing))
}

/// The volume a renderer is told: `volume` (held to 100), or exactly 0 while `silence` says a rule silences the wallpapers.
pub fn heard_volume(volume: u8, silence: Option<Silence>) -> u8 {
    if silence.is_some() { 0 } else { volume.min(100) }
}

/// The scan period of the others-silent rule for a `VolumeSilentSensitivity` of `seconds`, held to 1..=10 seconds.
pub fn scan_period(seconds: u8) -> Duration {
    Duration::from_secs(u64::from(seconds.clamp(MIN_SECONDS, MAX_SECONDS)))
}

/// The thread that asks `probe` whether another application plays sound every period and calls `on_change` when the answer
/// differs from the last one (it starts as "nobody plays"). Dropping it ends and joins the thread.
pub struct Scanner {
    period_ms: Arc<AtomicU32>,
    /// Dropping it ends the worker's wait.
    stop: Option<Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl Scanner {
    /// Starts the thread; `None` when it cannot start.
    pub fn start(
        period: Duration,
        mut probe: impl FnMut() -> bool + Send + 'static,
        on_change: impl Fn(bool) + Send + 'static,
    ) -> Option<Self> {
        let period_ms = Arc::new(AtomicU32::new(millis(period)));
        let (stop, stopped) = bounded::<()>(0);
        let wait = Arc::clone(&period_ms);
        let spawned = thread::Builder::new().name("sound-scan".to_owned()).spawn(move || {
            let mut last = false;
            loop {
                let now = probe();
                if now != last {
                    last = now;
                    on_change(now);
                }
                match stopped.recv_timeout(Duration::from_millis(u64::from(wait.load(Ordering::Relaxed)))) {
                    Err(RecvTimeoutError::Timeout) => {}
                    // The sender went away (or sent): the module is off.
                    _ => return,
                }
            }
        });
        match spawned {
            Ok(worker) => Some(Self {
                period_ms,
                stop: Some(stop),
                worker: Some(worker),
            }),
            Err(error) => {
                tracing::error!(%error, "the sound scan thread could not start");
                None
            }
        }
    }

    /// The period from the next wait on.
    pub fn set_period(&self, period: Duration) {
        self.period_ms.store(millis(period), Ordering::Relaxed);
    }
}

fn millis(period: Duration) -> u32 {
    u32::try_from(period.as_millis()).unwrap_or(u32::MAX).max(1)
}

impl Drop for Scanner {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            tracing::error!("the sound scan thread panicked");
        }
    }
}

/// The sound rules module of the service. It exists as a value always, but starts nothing (no timer, no thread) while both
/// rules are off.
pub struct SoundModule {
    rules: SoundRules,
    /// Whether the desktop was in front at the last poll; true while the desktop rule is off or not polled yet.
    focused: bool,
    /// Whether another application played sound at the last scan; false while the others-silent rule is off.
    others: bool,
    timer: bool,
    scanner: Option<Scanner>,
    /// Whether the missing capability of the others-silent rule was logged.
    warned: bool,
}

impl SoundModule {
    /// A module with both rules off.
    pub fn new() -> Self {
        Self {
            rules: SoundRules::default(),
            focused: true,
            others: false,
            timer: false,
            scanner: None,
            warned: false,
        }
    }

    /// The volume the wallpapers play at for the saved Engine Volume `volume` and the rules and signals as they are now.
    pub fn effective_volume(&self, volume: u8) -> u8 {
        effective_volume(volume, self.rules, self.focused, self.others)
    }

    /// What silences the wallpapers now.
    pub fn silence(&self) -> Option<Silence> {
        silence(self.rules, self.focused, self.others)
    }

    /// Starts or stops what the rules need and returns the timer commands. `detects` is whether the OS can see another
    /// application's sound; `make_scanner` builds the scan thread for a period and is called only while the others-silent
    /// rule is on and no scanner runs.
    pub fn follow(
        &mut self,
        rules: SoundRules,
        sensitivity: u8,
        detects: bool,
        make_scanner: impl FnOnce(Duration) -> Option<Scanner>,
    ) -> Vec<TimerCommand> {
        let was_on = self.rules.any();
        self.rules = rules;
        let mut commands = Vec::new();
        if rules.any() && !was_on {
            start_module(MODULE, true, || Ok::<(), sucrose_platform::PlatformError>(()));
        } else if !rules.any() && was_on {
            module_off(MODULE);
        }
        if rules.desktop && !self.timer {
            self.timer = true;
            commands.push(TimerCommand::Arm {
                id: SOUND_TIMER,
                ms: DESKTOP_POLL_MS,
            });
        } else if !rules.desktop && self.timer {
            self.timer = false;
            commands.push(TimerCommand::Kill(SOUND_TIMER));
        }
        if !rules.desktop {
            self.focused = true;
        }
        let period = scan_period(sensitivity);
        if !rules.silent {
            self.scanner = None;
            self.others = false;
        } else if let Some(scanner) = &self.scanner {
            scanner.set_period(period);
        } else if detects {
            self.scanner = make_scanner(period);
        } else if !self.warned {
            self.warned = true;
            tracing::warn!("this OS cannot see another application's sound: the silent rule stays off");
        }
        commands
    }

    /// The desktop rule's poll: `class` is the class of the foreground window, `None` when there is none (which counts as
    /// the desktop). Ignored while the desktop rule is off.
    pub fn poll_desktop(&mut self, class: Option<&str>) {
        if self.rules.desktop {
            self.focused = desktop_has_focus(class);
        }
    }

    /// The scanner's answer. Ignored while no scanner runs, so a late answer of a scanner that was just stopped changes nothing.
    pub fn set_others(&mut self, playing: bool) {
        if self.scanner.is_some() {
            self.others = playing;
        }
    }

    /// Whether the scan thread runs.
    #[cfg(test)]
    pub fn scanning(&self) -> bool {
        self.scanner.is_some()
    }

    /// Whether the desktop timer is armed.
    pub fn polling(&self) -> bool {
        self.timer
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, atomic::AtomicUsize};

    use super::*;

    const BOTH: SoundRules = SoundRules {
        desktop: true,
        silent: true,
    };
    const DESKTOP: SoundRules = SoundRules {
        desktop: true,
        silent: false,
    };
    const SILENT: SoundRules = SoundRules {
        desktop: false,
        silent: true,
    };

    #[test]
    fn the_desktop_rule_silences_while_another_window_is_in_front() {
        assert_eq!(effective_volume(80, DESKTOP, false, false), 0);
        assert_eq!(effective_volume(80, DESKTOP, true, false), 80);
    }

    #[test]
    fn the_silent_rule_silences_while_another_application_plays() {
        assert_eq!(effective_volume(80, SILENT, true, true), 0);
        assert_eq!(effective_volume(80, SILENT, true, false), 80);
    }

    #[test]
    fn with_both_rules_off_the_volume_is_the_global_volume_whatever_the_machine_does() {
        let off = SoundRules::default();
        for focused in [false, true] {
            for others in [false, true] {
                assert_eq!(effective_volume(80, off, focused, others), 80);
            }
        }
    }

    #[test]
    fn either_rule_silences_and_the_volume_returns_when_neither_does() {
        assert_eq!(effective_volume(80, BOTH, false, true), 0);
        assert_eq!(effective_volume(80, BOTH, false, false), 0);
        assert_eq!(effective_volume(80, BOTH, true, true), 0);
        assert_eq!(effective_volume(80, BOTH, true, false), 80);
    }

    #[test]
    fn a_rule_that_is_off_never_silences_whatever_its_signal_says() {
        assert_eq!(
            effective_volume(60, SILENT, false, false),
            60,
            "the desktop rule is off"
        );
        assert_eq!(effective_volume(60, DESKTOP, true, true), 60, "the silent rule is off");
    }

    #[test]
    fn the_effective_volume_is_a_whole_number_up_to_100_and_silence_is_exactly_zero() {
        assert_eq!(effective_volume(100, SoundRules::default(), true, false), 100);
        assert_eq!(effective_volume(200, SoundRules::default(), true, false), 100);
        assert_eq!(effective_volume(0, SoundRules::default(), true, false), 0);
        assert_eq!(effective_volume(100, DESKTOP, false, false), 0);
        assert_eq!(effective_volume(1, SoundRules::default(), true, false), 1);
    }

    #[test]
    fn the_silence_does_not_depend_on_the_order_the_rules_are_looked_at() {
        for desktop in [false, true] {
            for silent in [false, true] {
                for focused in [false, true] {
                    for others in [false, true] {
                        let rules = SoundRules { desktop, silent };
                        let expected = (desktop && !focused) || (silent && others);
                        assert_eq!(
                            silence(rules, focused, others).is_some(),
                            expected,
                            "{rules:?} {focused} {others}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_scan_period_is_the_sensitivity_in_seconds_held_to_one_to_ten() {
        assert_eq!(scan_period(0), Duration::from_secs(1));
        assert_eq!(scan_period(1), Duration::from_secs(1));
        assert_eq!(scan_period(5), Duration::from_secs(5));
        assert_eq!(scan_period(10), Duration::from_secs(10));
        assert_eq!(scan_period(11), Duration::from_secs(10));
        assert_eq!(scan_period(255), Duration::from_secs(10));
    }

    #[test]
    fn a_module_with_both_rules_off_starts_no_timer_and_no_thread() {
        let mut module = SoundModule::new();
        let mut built = false;

        let commands = module.follow(SoundRules::default(), 5, true, |_| {
            built = true;
            None
        });

        assert!(commands.is_empty());
        assert!(!built, "no scan thread is built");
        assert!(!module.scanning() && !module.polling());
        assert_eq!(module.silence(), None);
    }

    #[test]
    fn the_desktop_rule_arms_a_one_second_timer_and_the_silent_rule_a_scan_thread() {
        let mut module = SoundModule::new();
        let mut built = None;

        let commands = module.follow(BOTH, 3, true, |period| {
            built = Some(period);
            Scanner::start(Duration::from_secs(60), || false, |_| {})
        });

        assert_eq!(
            commands,
            vec![TimerCommand::Arm {
                id: SOUND_TIMER,
                ms: DESKTOP_POLL_MS
            }]
        );
        assert_eq!(built, Some(Duration::from_secs(3)));
        assert!(module.scanning() && module.polling());

        let again = module.follow(BOTH, 4, true, |_| panic!("a running scanner is not built again"));
        assert!(again.is_empty(), "the timer is armed once");
    }

    #[test]
    fn turning_both_rules_off_kills_the_timer_stops_the_thread_and_restores_the_sound() {
        let mut module = SoundModule::new();
        module.follow(BOTH, 5, true, |_| {
            Scanner::start(Duration::from_secs(60), || false, |_| {})
        });
        module.poll_desktop(Some("Chrome_WidgetWin_1"));
        module.set_others(true);
        assert_eq!(module.silence(), Some(Silence::Desktop));

        let commands = module.follow(SoundRules::default(), 5, true, |_| None);

        assert_eq!(commands, vec![TimerCommand::Kill(SOUND_TIMER)]);
        assert!(!module.scanning() && !module.polling());
        assert_eq!(module.silence(), None, "off rules never silence");
    }

    #[test]
    fn the_silent_rule_stays_off_where_the_os_cannot_see_other_sound() {
        let mut module = SoundModule::new();
        let mut built = false;

        let commands = module.follow(SILENT, 5, false, |_| {
            built = true;
            None
        });

        assert!(commands.is_empty());
        assert!(!built && !module.scanning());
        module.set_others(true);
        assert_eq!(module.silence(), None);
    }

    #[test]
    fn the_desktop_poll_follows_the_foreground_class_and_no_window_counts_as_the_desktop() {
        let mut module = SoundModule::new();
        module.follow(DESKTOP, 5, true, |_| None);
        assert_eq!(module.silence(), None, "nothing is polled yet");

        module.poll_desktop(Some("Chrome_WidgetWin_1"));
        assert_eq!(module.silence(), Some(Silence::Desktop));
        module.poll_desktop(Some("WorkerW"));
        assert_eq!(module.silence(), None);
        module.poll_desktop(Some("Notepad"));
        assert_eq!(module.silence(), Some(Silence::Desktop));
        module.poll_desktop(None);
        assert_eq!(module.silence(), None, "no foreground window is the desktop");
    }

    #[test]
    fn a_poll_while_the_desktop_rule_is_off_changes_nothing() {
        let mut module = SoundModule::new();
        module.follow(SILENT, 5, false, |_| None);

        module.poll_desktop(Some("Notepad"));

        assert_eq!(module.silence(), None);
    }

    #[test]
    fn a_late_answer_of_a_scanner_that_was_stopped_changes_nothing() {
        let mut module = SoundModule::new();
        module.follow(SILENT, 5, true, |_| {
            Scanner::start(Duration::from_secs(60), || false, |_| {})
        });
        module.follow(SoundRules::default(), 5, true, |_| None);

        module.set_others(true);
        module.follow(SILENT, 5, false, |_| None);

        assert_eq!(module.silence(), None);
    }

    #[test]
    fn the_scanner_reports_only_a_change_and_ends_when_dropped() {
        let answers = Arc::new(Mutex::new(vec![false, true, true, false, false].into_iter()));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let probes = Arc::new(AtomicUsize::new(0));
        let scanner = Scanner::start(
            Duration::from_millis(5),
            {
                let answers = Arc::clone(&answers);
                let probes = Arc::clone(&probes);
                move || {
                    probes.fetch_add(1, Ordering::SeqCst);
                    answers.lock().expect("lock").next().unwrap_or(false)
                }
            },
            {
                let seen = Arc::clone(&seen);
                move |playing| seen.lock().expect("lock").push(playing)
            },
        )
        .expect("the thread starts");

        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while probes.load(Ordering::SeqCst) < 5 && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        drop(scanner);

        assert_eq!(
            *seen.lock().expect("lock"),
            vec![true, false],
            "false to true to false, nothing else"
        );
        let after = probes.load(Ordering::SeqCst);
        thread::sleep(Duration::from_millis(30));
        assert_eq!(probes.load(Ordering::SeqCst), after, "no probe runs after the drop");
    }

    #[test]
    fn a_new_period_applies_from_the_next_wait() {
        let probes = Arc::new(AtomicUsize::new(0));
        let scanner = Scanner::start(
            Duration::from_secs(600),
            {
                let probes = Arc::clone(&probes);
                move || {
                    probes.fetch_add(1, Ordering::SeqCst);
                    false
                }
            },
            |_| {},
        )
        .expect("the thread starts");
        scanner.set_period(Duration::from_millis(5));
        // The first wait is the long one; dropping ends it at once.
        drop(scanner);
        assert_eq!(probes.load(Ordering::SeqCst), 1);
    }
}
