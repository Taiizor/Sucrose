//! The busy state of a worker (SVC-08): a job counts from the moment it is queued or taken until the service's main loop has
//! handled its last answer. That answer carries the job's [`BusyHold`] to the loop, which drops it once the answer has gone to
//! the Portal (and the loop has applied what the answer asks for, a restore or an Auto Start). So the busy state ends where the
//! answer is delivered: a Portal that has the answer is never told Busy for that job, while a request the loop takes before the
//! answer still is. A worker that cleared its state itself, before or after sending the answer, would get one of the two wrong.

use std::{
    fmt,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

/// The jobs of one worker that are not answered yet.
#[derive(Clone, Default)]
pub struct BusyCount(Arc<AtomicUsize>);

impl BusyCount {
    /// One more job that is not answered yet; it counts until the returned hold is dropped.
    pub fn hold(&self) -> BusyHold {
        self.0.fetch_add(1, Ordering::SeqCst);
        BusyHold(Arc::clone(&self.0))
    }

    /// Whether a job is not answered yet.
    pub fn any(&self) -> bool {
        self.0.load(Ordering::SeqCst) > 0
    }
}

/// One job that is not answered yet: its worker is busy while this lives. The job's last answer carries it to the service's main
/// loop, which drops it after handling the answer; a job that ends with no answer drops it when it ends.
#[must_use = "the worker counts as busy until the hold is dropped"]
pub struct BusyHold(Arc<AtomicUsize>);

impl Drop for BusyHold {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl fmt::Debug for BusyHold {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("BusyHold")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_is_busy_while_a_hold_lives() {
        let count = BusyCount::default();
        assert!(!count.any(), "a new count holds nothing");
        let first = count.hold();
        let second = count.clone().hold();
        assert!(count.any());
        drop(first);
        assert!(count.any(), "the second hold still counts");
        drop(second);
        assert!(!count.any(), "busy ends with the last hold");
    }
}
