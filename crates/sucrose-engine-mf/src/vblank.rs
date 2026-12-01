//! A blocking wait that the caller never waits on for longer than a bound (T-04-179, 04-88): the built-in player's worker
//! asks for the next vertical blank, a call that returns only when the display delivers one. A display that delivers
//! none (a disconnected or powered-off monitor, a driver reset) would keep `Player::shutdown` from ever returning, so the
//! blocking call runs on one helper thread and the caller waits for its answer with a timeout. No Windows API is used
//! here, so the logic is tested on every OS.

use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::Duration,
};

/// What one bounded wait came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// The blocking call returned success within the bound.
    Blank,
    /// The blocking call returned failure, or the helper is gone.
    Failed,
    /// The bound passed with no answer, or an earlier wait is still blocked.
    TimedOut,
}

/// The blocking call: `true` when it succeeded, `false` when it failed.
type Source = Box<dyn FnMut() -> bool + Send>;

/// Runs one blocking call at a time on a helper thread started on first use and answers within the caller's bound.
///
/// While an earlier request is still blocked, [`BoundedWait::wait`] answers [`Wait::TimedOut`] at once and queues
/// nothing, so a stuck call is never asked twice and no second helper starts. When the stuck call finally returns, its
/// stale answer is dropped and the next wait asks again. Dropping the waiter never joins the helper: the helper ends
/// when its blocking call returns (or at once when it is idle).
pub struct BoundedWait {
    /// The call, until the helper takes it on first use.
    source: Option<Source>,
    requests: Option<Sender<()>>,
    answers: Option<Receiver<bool>>,
    /// A request was sent and its answer has not been taken yet.
    pending: bool,
}

impl BoundedWait {
    /// A waiter around `wait`; the helper thread starts with the first [`BoundedWait::wait`].
    pub fn new(wait: impl FnMut() -> bool + Send + 'static) -> Self {
        Self {
            source: Some(Box::new(wait)),
            requests: None,
            answers: None,
            pending: false,
        }
    }

    /// Runs the blocking call on the helper and waits at most `bound` for it.
    pub fn wait(&mut self, bound: Duration) -> Wait {
        if let Some(mut source) = self.source.take() {
            let (request_tx, request_rx) = mpsc::channel::<()>();
            let (answer_tx, answer_rx) = mpsc::channel::<bool>();
            let spawned = thread::Builder::new().name("vblank-wait".to_owned()).spawn(move || {
                while request_rx.recv().is_ok() {
                    if answer_tx.send(source()).is_err() {
                        break;
                    }
                }
            });
            if spawned.is_err() {
                return Wait::Failed;
            }
            self.requests = Some(request_tx);
            self.answers = Some(answer_rx);
        }
        let (Some(requests), Some(answers)) = (&self.requests, &self.answers) else {
            return Wait::Failed;
        };
        if self.pending {
            match answers.try_recv() {
                // The stuck call came back: its answer is stale, so ask again below.
                Ok(_) => self.pending = false,
                Err(mpsc::TryRecvError::Empty) => return Wait::TimedOut,
                Err(mpsc::TryRecvError::Disconnected) => return Wait::Failed,
            }
        }
        if requests.send(()).is_err() {
            return Wait::Failed;
        }
        self.pending = true;
        match answers.recv_timeout(bound) {
            Ok(true) => {
                self.pending = false;
                Wait::Blank
            }
            Ok(false) => {
                self.pending = false;
                Wait::Failed
            }
            Err(RecvTimeoutError::Timeout) => Wait::TimedOut,
            Err(RecvTimeoutError::Disconnected) => Wait::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
            mpsc,
        },
        time::{Duration, Instant},
    };

    use super::{BoundedWait, Wait};

    const BOUND: Duration = Duration::from_millis(100);

    /// A source that blocks until the returned sender is dropped or sent to, counting its calls.
    fn stuck_source() -> (BoundedWait, Arc<AtomicUsize>, mpsc::Sender<()>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let (release, gate) = mpsc::channel::<()>();
        let counted = Arc::clone(&calls);
        let waiter = BoundedWait::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            let _ = gate.recv();
            true
        });
        (waiter, calls, release)
    }

    #[test]
    fn a_wait_that_never_returns_gives_up_within_the_bound() {
        let (mut waiter, _calls, _release) = stuck_source();
        let started = Instant::now();
        assert_eq!(waiter.wait(BOUND), Wait::TimedOut);
        let elapsed = started.elapsed();
        assert!(elapsed >= BOUND, "gave up early: {elapsed:?}");
        assert!(
            elapsed < BOUND + Duration::from_millis(400),
            "gave up late: {elapsed:?}"
        );
    }

    #[test]
    fn a_second_wait_while_the_first_is_stuck_returns_at_once() {
        let (mut waiter, calls, _release) = stuck_source();
        assert_eq!(waiter.wait(BOUND), Wait::TimedOut);
        let started = Instant::now();
        assert_eq!(waiter.wait(BOUND), Wait::TimedOut);
        assert!(started.elapsed() < Duration::from_millis(20), "the second wait blocked");
        assert_eq!(calls.load(Ordering::SeqCst), 1, "the stuck call was asked twice");
    }

    #[test]
    fn a_blank_that_comes_is_reported() {
        let mut waiter = BoundedWait::new(|| true);
        assert_eq!(waiter.wait(BOUND), Wait::Blank);
        assert_eq!(waiter.wait(BOUND), Wait::Blank);
    }

    #[test]
    fn a_failed_wait_is_reported_as_failed() {
        let mut waiter = BoundedWait::new(|| false);
        assert_eq!(waiter.wait(BOUND), Wait::Failed);
    }

    #[test]
    fn dropping_a_stuck_waiter_returns_at_once() {
        let (mut waiter, _calls, _release) = stuck_source();
        assert_eq!(waiter.wait(BOUND), Wait::TimedOut);
        let started = Instant::now();
        drop(waiter);
        assert!(
            started.elapsed() < Duration::from_millis(50),
            "the drop joined the helper"
        );
    }

    #[test]
    fn a_stuck_call_that_returns_late_lets_the_next_wait_ask_again() {
        let (mut waiter, calls, release) = stuck_source();
        assert_eq!(waiter.wait(BOUND), Wait::TimedOut);
        // The stuck call comes back; the next wait takes its stale answer and asks again, which blocks on the gate.
        release.send(()).expect("the helper is alive");
        std::thread::sleep(Duration::from_millis(50));
        release.send(()).expect("the helper is alive");
        assert_eq!(waiter.wait(BOUND), Wait::Blank);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}
