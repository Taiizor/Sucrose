//! The one way the unit tests of this binary capture tracing output.
//!
//! A scoped subscriber alone is not enough, and the reason is in tracing-core 0.1.36 (the version `Cargo.lock` pins). Every callsite
//! caches one `Interest` for the whole process, and that interest is built the first time any thread reaches the callsite
//! (`callsite.rs`, `DefaultCallsite::register`, which calls `rebuild_callsite_interest` with `DISPATCHERS.rebuilder()`). While exactly one
//! dispatcher is registered the rebuilder is `Rebuilder::JustOne` (`Dispatchers::register_dispatch` sets `has_just_one` to "at most one
//! registered"), and its `for_each` asks `dispatcher::get_default` on the thread that reached the callsite, not every registered dispatcher.
//! A test thread that has no capture gets the none dispatch, `NoSubscriber::register_callsite` answers `never`, and the callsite keeps
//! `Interest::never()` until the next dispatcher registration rebuilds every callsite. A capture whose own `Dispatch` was registered
//! before that thread reached the callsite loses its events from it: CI run 50054245119 (Windows x86_64) failed
//! `power_override::tests::a_request_logs_its_verb_and_never_waits_for_the_prompt` with the captured lines `[]`, and the same
//! race shows locally as roughly one failure in 300 runs of that module under CPU load.
//!
//! The workaround the captures of `telemetry.rs` and `notices.rs` had (asking tracing-core to rebuild every callsite inside the capture)
//! only narrowed the window: a callsite first reached on another thread after that rebuild was still cached as `never`.
//!
//! The rule: every scoped log capture of the sucrose unit-test binary goes through [`with_subscriber`];
//! `every_log_capture_of_the_unit_tests_goes_through_with_subscriber` keeps it so.

/// The process-wide subscriber that keeps a callsite from being cached as `never`.
///
/// It stays registered for the whole process, so from the first capture on tracing-core rebuilds a new callsite's interest from every
/// registered dispatcher (more than one is registered, so `Rebuilder::JustOne` no longer applies). Its `sometimes` keeps the combined
/// interest from being `never`, and the capturing thread's own subscriber decides per event. A thread without a capture reaches this
/// guard, whose `enabled` is false, so its events go nowhere as before (`tracing::enabled!` at DEBUG in `render.rs` still reads false there).
///
/// It is the only global subscriber of the unit-test binary: `crash.rs` sets its own only in a child process that runs
/// `child_entry_of_the_unwind_test` alone with `--exact`, where this module is never called.
struct InterestGuard;

impl tracing::Subscriber for InterestGuard {
    fn register_callsite(&self, _: &'static tracing::Metadata<'static>) -> tracing::subscriber::Interest {
        // The trait default turns `enabled == false` into `never`, which is the very thing this guard prevents.
        tracing::subscriber::Interest::sometimes()
    }

    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        false
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

    fn event(&self, _: &tracing::Event<'_>) {}

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}

/// Installs [`InterestGuard`] once per process.
fn install_guard() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        tracing::subscriber::set_global_default(InterestGuard)
            .expect("the guard is the only global subscriber of the sucrose unit-test binary");
        // A callsite another thread was registering while the guard went in is evaluated again.
        tracing::callsite::rebuild_interest_cache();
    });
}

/// Runs `run` once with `subscriber` as the default subscriber of this thread and returns its value.
///
/// The process-wide interest guard goes in first, so a callsite another thread reached before or during this capture is never cached
/// as `never` for it (see the module doc).
pub(crate) fn with_subscriber<S, T>(subscriber: S, run: impl FnOnce() -> T) -> T
where
    S: tracing::Subscriber + Send + Sync + 'static,
{
    install_guard();
    tracing::subscriber::with_default(subscriber, run)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, PoisonError};

    use super::with_subscriber;

    /// Collects the message of every event logged on the thread that runs the capture, one line each.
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
            let mut line = String::new();
            event.record(&mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                if field.name() == "message" {
                    use std::fmt::Write as _;
                    let _ = write!(line, "{value:?}");
                }
            });
            self.0.lock().unwrap_or_else(PoisonError::into_inner).push(line);
        }

        fn enter(&self, _: &tracing::span::Id) {}

        fn exit(&self, _: &tracing::span::Id) {}
    }

    /// The one callsite of the race test; nothing else in the crate logs this line.
    fn reached_by_both_threads() {
        tracing::info!("reached by both threads");
    }

    const CHILD: &str = "SUCROSE_CAPTURE_RACE_CHILD";

    /// The child half of [`a_callsite_first_reached_on_another_thread_during_a_capture_still_reaches_it`]: with the marker set it runs the
    /// race; without it (every normal run) it does nothing.
    #[test]
    fn child_entry_of_the_capture_race_test() {
        if std::env::var_os(CHILD).is_none() {
            return;
        }
        let collector = Collector::default();
        let lines = Arc::clone(&collector.0);
        with_subscriber(collector, || {
            std::thread::spawn(reached_by_both_threads)
                .join()
                .expect("the other thread logs without a panic");
            reached_by_both_threads();
        });
        let lines = lines.lock().unwrap_or_else(PoisonError::into_inner).clone();
        assert_eq!(
            lines
                .iter()
                .filter(|line| line.contains("reached by both threads"))
                .count(),
            1,
            "{lines:?}"
        );
    }

    /// A capture still sees a callsite that another thread, without a capture, reached first while the capture was the only registered
    /// dispatcher. It runs in a child process that runs only [`child_entry_of_the_capture_race_test`]: no other test registers a
    /// dispatcher there, so the other thread reaches the callsite under `Rebuilder::JustOne` every time, instead of by timing.
    #[test]
    fn a_callsite_first_reached_on_another_thread_during_a_capture_still_reaches_it() {
        let exe = std::env::current_exe().expect("the test binary");
        let output = std::process::Command::new(&exe)
            .args([
                "--exact",
                "test_log::tests::child_entry_of_the_capture_race_test",
                "--test-threads=1",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .expect("the child runs");
        assert!(
            output.status.success(),
            "the child failed\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// Every .rs file under the crate's src folder, test_log.rs excluded, as (path relative to src, text).
    fn sources(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).expect("the src folder reads") {
            let path = entry.expect("a src entry reads").path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|extension| extension == "rs")
                && path.file_name() != Some("test_log.rs".as_ref())
            {
                let text = std::fs::read_to_string(&path).expect("a source file reads");
                out.push((path.to_string_lossy().replace('\\', "/"), text));
            }
        }
    }

    /// A scoped capture that bypasses [`with_subscriber`] can lose a callsite another test thread reached first, so none may exist.
    #[test]
    fn every_log_capture_of_the_unit_tests_goes_through_with_subscriber() {
        let mut files = Vec::new();
        sources(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        assert!(!files.is_empty(), "the scan found no source files");
        let mut found = Vec::new();
        for (path, text) in &files {
            for (number, line) in text.lines().enumerate() {
                let code = line.trim_start();
                if !code.starts_with("//") && (code.contains("with_default(") || code.contains("set_default(")) {
                    found.push(format!("{path}:{}", number + 1));
                }
            }
        }
        assert!(
            found.is_empty(),
            "capture tracing output only through crate::test_log::with_subscriber, because a scoped subscriber alone can miss a callsite another test thread reached first: {found:?}"
        );
    }
}
