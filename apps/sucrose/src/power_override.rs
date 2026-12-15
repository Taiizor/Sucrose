//! The Stay Awake override, the service's side (05-84, D-065): turning Stay Awake off asks the elevated helper for
//! `power-override-add` and turning it on for `power-override-remove`, each through the OS's own permission prompt (legacy
//! `Power.OverrideBrowserWakeLock(!State)` in the Wallpaper page's Stay Awake handler).
//!
//! Only an accepted Stay Awake change that moves the stored value asks ([`wanted_verb`], one call site in the service's
//! change handler): a service start, Reset Settings, Restore Settings and the settings migration never do, so a user who never
//! toggles Stay Awake gets no override. The prompt waits for the user, so the request runs on a thread of its own and the
//! service loop never waits for it. A refused prompt changes nothing else: the setting stays as the user set it, the refusal is
//! logged, and the next toggle asks again.
//!
//! The call that raises the prompt is injected ([`PowerOverrideWorker::new`]). The service's `run` is the one place that passes
//! the OS's elevation call; every test passes a recording fake, so no test can raise a permission prompt.

use std::{
    collections::VecDeque,
    panic::AssertUnwindSafe,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
};

use sucrose_platform::{ElevateError, ElevatedVerb};

/// The call that runs a verb in the elevated helper.
pub type Elevate = Arc<dyn Fn(ElevatedVerb) -> Result<(), ElevateError> + Send + Sync>;

/// The verb a Stay Awake change asks for: off asks for the override (the web engines' own requests are then ignored), on asks
/// for its removal, an unchanged value asks for nothing.
#[must_use]
pub fn wanted_verb(old: bool, new: bool) -> Option<ElevatedVerb> {
    match (old, new) {
        (true, false) => Some(ElevatedVerb::PowerOverrideAdd),
        (false, true) => Some(ElevatedVerb::PowerOverrideRemove),
        _ => None,
    }
}

/// How one request ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// The helper did its work.
    Done,
    /// The user refused the OS's prompt.
    Refused,
    /// Anything else, an OS without the helper included.
    Failed,
}

/// What the worker thread still has to do.
#[derive(Default)]
struct Work {
    /// The verbs asked for, in the order they were asked.
    queue: VecDeque<ElevatedVerb>,
    /// Whether the thread exists: one thread carries out the queue, and none exists while there is nothing to do.
    running: bool,
}

/// The queue of the override requests and the thread that carries them out one after the other.
pub struct PowerOverrideWorker {
    elevate: Elevate,
    work: Arc<(Mutex<Work>, Condvar)>,
}

fn locked(work: &Mutex<Work>) -> MutexGuard<'_, Work> {
    work.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PowerOverrideWorker {
    /// A worker that runs its verbs through `elevate`.
    #[must_use]
    pub fn new(elevate: Elevate) -> Self {
        Self {
            elevate,
            work: Arc::new((Mutex::new(Work::default()), Condvar::new())),
        }
    }

    /// Asks for `verb` on the worker thread, after the requests asked before it. Never waits for the prompt and never touches
    /// the settings.
    pub fn request(&self, verb: ElevatedVerb) {
        tracing::info!(verb = %verb.as_arg(), "power override requested");
        let (work, _) = &*self.work;
        let mut state = locked(work);
        state.queue.push_back(verb);
        if state.running {
            return;
        }
        state.running = true;
        let elevate = Arc::clone(&self.elevate);
        let shared = Arc::clone(&self.work);
        let started = thread::Builder::new()
            .name("power-override".to_owned())
            .spawn(move || run(&elevate, &shared));
        if let Err(error) = started {
            tracing::warn!(%error, "power override failed: the thread cannot start");
            state.queue.clear();
            state.running = false;
        }
    }

    /// Returns once every request asked so far has been carried out.
    #[cfg(test)]
    fn settle(&self) {
        let (work, idle) = &*self.work;
        let mut state = locked(work);
        while state.running || !state.queue.is_empty() {
            state = idle.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// The worker thread: carries out the queue in order and ends when it is empty.
fn run(elevate: &Elevate, shared: &(Mutex<Work>, Condvar)) {
    let (work, idle) = shared;
    loop {
        let verb = {
            let mut state = locked(work);
            let Some(verb) = state.queue.pop_front() else {
                state.running = false;
                idle.notify_all();
                return;
            };
            verb
        };
        if std::panic::catch_unwind(AssertUnwindSafe(|| carry_out(elevate.as_ref(), verb))).is_err() {
            tracing::error!(verb = %verb.as_arg(), "the power override request panicked");
        }
    }
}

/// Runs `verb` through `elevate` and logs how it ended.
fn carry_out(
    elevate: &(dyn Fn(ElevatedVerb) -> Result<(), ElevateError> + Send + Sync),
    verb: ElevatedVerb,
) -> Outcome {
    match elevate(verb) {
        Ok(()) => {
            tracing::info!(verb = %verb.as_arg(), "power override done");
            Outcome::Done
        }
        Err(ElevateError::UacRefused) => {
            tracing::warn!(verb = %verb.as_arg(), "power override refused");
            Outcome::Refused
        }
        Err(error) => {
            tracing::warn!(verb = %verb.as_arg(), %error, "power override failed");
            Outcome::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::settings_host::SettingsHost;
    use sucrose_ipc::portal::SettingChange;

    /// The verbs a fake elevator was asked for, and the answer it gives.
    fn recording(answer: Result<(), ElevateError>) -> (Elevate, Arc<Mutex<Vec<ElevatedVerb>>>) {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&asked);
        let elevate: Elevate = Arc::new(move |verb| {
            record.lock().unwrap_or_else(PoisonError::into_inner).push(verb);
            answer.clone()
        });
        (elevate, asked)
    }

    fn asked(list: &Arc<Mutex<Vec<ElevatedVerb>>>) -> Vec<ElevatedVerb> {
        list.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Collects every event logged on the thread that runs [`lines_during`], one `message field=value` line each.
    #[derive(Default)]
    struct Collector(Arc<Mutex<Vec<String>>>);

    impl tracing::Subscriber for Collector {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }

        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }

        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

        fn event(&self, event: &tracing::Event<'_>) {
            use std::fmt::Write as _;
            let mut line = String::new();
            event.record(&mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                if field.name() == "message" {
                    let _ = write!(line, "{value:?} ");
                } else {
                    let _ = write!(line, "{}={value:?} ", field.name());
                }
            });
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(line.trim_end().to_owned());
        }

        fn enter(&self, _: &tracing::span::Id) {}

        fn exit(&self, _: &tracing::span::Id) {}
    }

    /// Runs `run` and returns its value with the events it logged on this thread.
    fn lines_during<T>(run: impl FnOnce() -> T) -> (T, Vec<String>) {
        let collector = Collector::default();
        let lines = Arc::clone(&collector.0);
        let value = tracing::subscriber::with_default(collector, run);
        let lines = lines.lock().unwrap_or_else(PoisonError::into_inner).clone();
        (value, lines)
    }

    #[test]
    fn stay_awake_off_asks_for_add_and_on_for_remove() {
        assert_eq!(wanted_verb(true, false), Some(ElevatedVerb::PowerOverrideAdd));
        assert_eq!(wanted_verb(false, true), Some(ElevatedVerb::PowerOverrideRemove));
        assert_eq!(wanted_verb(true, true), None, "an unchanged value asks nothing");
        assert_eq!(wanted_verb(false, false), None);

        let (elevate, list) = recording(Ok(()));
        let worker = PowerOverrideWorker::new(elevate);
        for (old, new) in [(true, false), (true, true), (false, true), (false, false)] {
            if let Some(verb) = wanted_verb(old, new) {
                worker.request(verb);
            }
        }
        worker.settle();

        assert_eq!(
            asked(&list),
            [ElevatedVerb::PowerOverrideAdd, ElevatedVerb::PowerOverrideRemove],
            "one prompt per toggle, in the order of the toggles"
        );
    }

    #[test]
    fn requests_run_one_after_the_other_in_the_order_asked() {
        let (elevate, list) = recording(Ok(()));
        let worker = PowerOverrideWorker::new(elevate);

        for _ in 0..20 {
            worker.request(ElevatedVerb::PowerOverrideAdd);
            worker.request(ElevatedVerb::PowerOverrideRemove);
        }
        worker.settle();

        let verbs = asked(&list);
        assert_eq!(verbs.len(), 40);
        for pair in verbs.chunks(2) {
            assert_eq!(
                pair,
                [ElevatedVerb::PowerOverrideAdd, ElevatedVerb::PowerOverrideRemove]
            );
        }
    }

    #[test]
    fn a_refused_prompt_keeps_the_setting_and_is_logged() {
        let dir = std::env::temp_dir().join(format!("sucrose-power-override-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(dir.clone());
        let (mut host, _) = SettingsHost::open(&dir, None);
        host.update(|settings| settings.engine.stay_awake = true)
            .expect("the settings are saved");
        let (elevate, list) = recording(Err(ElevateError::UacRefused));

        // What the service does for an accepted change: store it, then ask for the verb the stored value calls for.
        let before = host.settings().engine.stay_awake;
        host.apply(SettingChange::StayAwake(false))
            .expect("the change is stored");
        let verb = wanted_verb(before, host.settings().engine.stay_awake).expect("turning it off asks");
        let (outcome, lines) = lines_during(|| carry_out(elevate.as_ref(), verb));

        assert_eq!(outcome, Outcome::Refused);
        assert_eq!(asked(&list), [ElevatedVerb::PowerOverrideAdd]);
        assert!(
            !host.settings().engine.stay_awake,
            "the setting stays as the user set it"
        );
        assert!(
            lines.iter().any(|line| line.contains("power override refused")),
            "the refusal is logged: {lines:?}"
        );
        assert!(
            !lines.iter().any(|line| line.contains("power override done")),
            "and nothing says it was done: {lines:?}"
        );
    }

    #[test]
    fn a_failed_request_is_logged_with_its_error_and_a_done_one_says_done() {
        let (failing, _) = recording(Err(ElevateError::Failed(
            "an elevated step is not supported on this OS".to_owned(),
        )));
        let (failed, lines) = lines_during(|| carry_out(failing.as_ref(), ElevatedVerb::PowerOverrideRemove));
        assert_eq!(failed, Outcome::Failed);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("power override failed") && line.contains("not supported on this OS")),
            "{lines:?}"
        );

        let (working, _) = recording(Ok(()));
        let (done, lines) = lines_during(|| carry_out(working.as_ref(), ElevatedVerb::PowerOverrideAdd));
        assert_eq!(done, Outcome::Done);
        assert!(
            lines.iter().any(|line| line.contains("power override done")),
            "{lines:?}"
        );
    }

    #[test]
    fn a_request_logs_its_verb_and_never_waits_for_the_prompt() {
        let release = Arc::new((Mutex::new(false), Condvar::new()));
        let gate = Arc::clone(&release);
        let elevate: Elevate = Arc::new(move |_| {
            let (open, changed) = &*gate;
            let mut open = open.lock().unwrap_or_else(PoisonError::into_inner);
            while !*open {
                open = changed.wait(open).unwrap_or_else(PoisonError::into_inner);
            }
            Ok(())
        });
        let worker = PowerOverrideWorker::new(elevate);

        // The elevator waits until the test lets it go, so this returns only because the request does not wait for it.
        let ((), lines) = lines_during(|| worker.request(ElevatedVerb::PowerOverrideAdd));

        assert!(
            lines
                .iter()
                .any(|line| line.contains("power override requested") && line.contains("power-override-add")),
            "{lines:?}"
        );
        let (open, changed) = &*release;
        *open.lock().unwrap_or_else(PoisonError::into_inner) = true;
        changed.notify_all();
        worker.settle();
    }
}
