//! The worker of the slow signals of the performance rules (D-008, D-23, D-36): the signals that cost a scan of the OS and
//! are not announced by an event. Today that is the process list, for the Remote rule (a remote-control tool runs) and
//! the Virtual rule (a virtual machine or emulator runs).
//!
//! A [`SignalWorker`] exists only while one of its rules is armed. It samples on its own thread and cadence and
//! publishes the latest answer through atomics, which the governor tick copies without ever waiting for the worker; the
//! tick of the service loop never blocks on a process scan. Dropping the worker ends and joins its thread.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use crossbeam_channel::{RecvTimeoutError, Sender, bounded};
use sucrose_core::process_lists::{REMOTE_TOOLS, VIRTUAL_APPS, matched};
use sucrose_sysinfo::ProcessWatch;

use crate::modules::module_off;

/// How often the running processes are read. The D-36 spike found a non-elevated session may not subscribe to the process
/// start trace, so the watcher takes a snapshot of the processes every 2 s.
pub const PROCESS_POLL: Duration = Duration::from_secs(2);

/// The name the module logs under.
const MODULE: &str = "process watch";

/// Which slow signals the armed rules need.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wants {
    /// The Remote rule is armed: look for a tool of the remote list.
    pub remote_tool: bool,
    /// The Virtual rule is armed: look for a program of the virtual list.
    pub virtual_app: bool,
}

impl Wants {
    /// Whether anything is wanted at all; with nothing no worker exists.
    pub fn any(self) -> bool {
        self.remote_tool || self.virtual_app
    }
}

/// The latest answers of the worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SlowSignals {
    /// A remote-control tool of the legacy list runs.
    pub remote_tool: bool,
    /// A virtual machine or emulator program of the legacy list runs.
    pub virtual_app: bool,
}

#[derive(Debug, Default)]
struct Shared {
    remote_tool: AtomicBool,
    virtual_app: AtomicBool,
}

/// Gives the names of the running processes, or why they could not be read.
type NameSource = Box<dyn FnMut() -> Result<Vec<String>, String> + Send>;

/// The running worker; none of its lists is looked at unless its rule is armed.
#[derive(Debug)]
pub struct SignalWorker {
    wants: Wants,
    shared: Arc<Shared>,
    /// Dropping it ends the worker's wait.
    stop: Option<Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl SignalWorker {
    /// Starts the worker for `wants` on the real process list. Where the OS gives no list the worker is inert: it logs
    /// that once and both signals stay false.
    pub fn start(wants: Wants) -> Self {
        match ProcessWatch::start() {
            Ok(mut watch) => Self::spawn(
                wants,
                PROCESS_POLL,
                Box::new(move || watch.names().map_err(|error| error.to_string())),
            ),
            Err(error) => {
                tracing::warn!(%error, "the process list cannot be read: the Remote and Virtual rules see no tool or program");
                Self::inert(wants)
            }
        }
    }

    fn inert(wants: Wants) -> Self {
        Self {
            wants,
            shared: Arc::default(),
            stop: None,
            worker: None,
        }
    }

    fn spawn(wants: Wants, interval: Duration, source: NameSource) -> Self {
        let shared = Arc::new(Shared::default());
        let (stop, stopped) = bounded::<()>(0);
        let published = Arc::clone(&shared);
        let spawned = thread::Builder::new()
            .name("process-watch".to_owned())
            .spawn(move || run(wants, &published, &stopped, interval, source));
        match spawned {
            Ok(worker) => {
                tracing::info!(
                    name = MODULE,
                    remote = wants.remote_tool,
                    virtual_app = wants.virtual_app,
                    "module started"
                );
                Self {
                    wants,
                    shared,
                    stop: Some(stop),
                    worker: Some(worker),
                }
            }
            Err(error) => {
                tracing::error!(%error, "the process watch thread could not start");
                Self::inert(wants)
            }
        }
    }

    /// What this worker was started for.
    pub fn wants(&self) -> Wants {
        self.wants
    }

    /// The latest answers; a signal that is not wanted is false.
    pub fn latest(&self) -> SlowSignals {
        SlowSignals {
            remote_tool: self.shared.remote_tool.load(Ordering::Relaxed),
            virtual_app: self.shared.virtual_app.load(Ordering::Relaxed),
        }
    }
}

impl Drop for SignalWorker {
    fn drop(&mut self) {
        // Closing the channel wakes the worker at once; the join ends the thread before the module is gone.
        drop(self.stop.take());
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            tracing::error!("the process watch thread panicked");
        }
        module_off(MODULE);
    }
}

/// The name of the list entry that matched last, so a log line is written when it changes and never per sample.
#[derive(Default)]
struct LastMatch(Option<&'static str>);

impl LastMatch {
    /// Records `now` and returns whether it is a new entry; only a list entry is ever passed in.
    fn changed(&mut self, now: Option<&'static str>) -> bool {
        let changed = self.0 != now;
        self.0 = now;
        changed
    }
}

fn run(
    wants: Wants,
    shared: &Shared,
    stopped: &crossbeam_channel::Receiver<()>,
    interval: Duration,
    mut source: NameSource,
) {
    let mut remote = LastMatch::default();
    let mut virtual_app = LastMatch::default();
    let mut failed = false;
    loop {
        match source() {
            Ok(names) => {
                failed = false;
                let names = names.iter().map(String::as_str);
                let remote_now = if wants.remote_tool {
                    matched(names.clone(), REMOTE_TOOLS)
                } else {
                    None
                };
                let virtual_now = if wants.virtual_app {
                    matched(names, VIRTUAL_APPS)
                } else {
                    None
                };
                if remote.changed(remote_now) {
                    match remote_now {
                        Some(name) => tracing::info!(name, "remote tool matched"),
                        None => tracing::info!("remote tool gone"),
                    }
                }
                if virtual_app.changed(virtual_now) {
                    match virtual_now {
                        Some(name) => tracing::info!(name, "virtual app matched"),
                        None => tracing::info!("virtual app gone"),
                    }
                }
                shared.remote_tool.store(remote_now.is_some(), Ordering::Relaxed);
                shared.virtual_app.store(virtual_now.is_some(), Ordering::Relaxed);
            }
            Err(error) => {
                // An unreadable list matches nothing; the failure is logged once until a read works again.
                if !failed {
                    failed = true;
                    tracing::warn!(%error, "the process list could not be read");
                }
                remote.changed(None);
                virtual_app.changed(None);
                shared.remote_tool.store(false, Ordering::Relaxed);
                shared.virtual_app.store(false, Ordering::Relaxed);
            }
        }
        match stopped.recv_timeout(interval) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{Arc, Mutex, PoisonError},
        time::{Duration, Instant},
    };

    use super::{SignalWorker, SlowSignals, Wants};

    const FAST: Duration = Duration::from_millis(10);

    type Names = Arc<Mutex<Result<Vec<String>, String>>>;

    fn names(list: &[&str]) -> Names {
        Arc::new(Mutex::new(Ok(list.iter().map(|name| (*name).to_owned()).collect())))
    }

    fn set(names: &Names, list: Result<Vec<&str>, &str>) {
        *names.lock().unwrap_or_else(PoisonError::into_inner) = list
            .map(|list| list.into_iter().map(str::to_owned).collect())
            .map_err(str::to_owned);
    }

    fn worker(wants: Wants, names: &Names) -> SignalWorker {
        let names = Arc::clone(names);
        SignalWorker::spawn(
            wants,
            FAST,
            Box::new(move || names.lock().unwrap_or_else(PoisonError::into_inner).clone()),
        )
    }

    fn both() -> Wants {
        Wants {
            remote_tool: true,
            virtual_app: true,
        }
    }

    fn wait_for(worker: &SignalWorker, wanted: SlowSignals) -> bool {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if worker.latest() == wanted {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn a_remote_tool_and_a_virtual_program_are_told_apart() {
        let list = names(&["explorer.exe", "AnyDesk.exe"]);
        let worker = worker(both(), &list);
        assert!(wait_for(
            &worker,
            SlowSignals {
                remote_tool: true,
                virtual_app: false
            }
        ));
        set(&list, Ok(vec!["explorer.exe", "VBoxSVC.exe"]));
        assert!(wait_for(
            &worker,
            SlowSignals {
                remote_tool: false,
                virtual_app: true
            }
        ));
        set(&list, Ok(vec!["explorer.exe"]));
        assert!(wait_for(&worker, SlowSignals::default()));
    }

    #[test]
    fn a_list_that_is_not_wanted_is_never_looked_at() {
        let list = names(&["anydesk.exe", "vmware.exe"]);
        let remote_only = worker(
            Wants {
                remote_tool: true,
                virtual_app: false,
            },
            &list,
        );
        assert!(wait_for(
            &remote_only,
            SlowSignals {
                remote_tool: true,
                virtual_app: false
            }
        ));
        let virtual_only = worker(
            Wants {
                remote_tool: false,
                virtual_app: true,
            },
            &list,
        );
        assert!(wait_for(
            &virtual_only,
            SlowSignals {
                remote_tool: false,
                virtual_app: true
            }
        ));
    }

    #[test]
    fn an_unreadable_list_matches_nothing() {
        let list = names(&["anydesk.exe"]);
        let worker = worker(both(), &list);
        assert!(wait_for(
            &worker,
            SlowSignals {
                remote_tool: true,
                virtual_app: false
            }
        ));
        set(&list, Err("access denied"));
        assert!(wait_for(&worker, SlowSignals::default()));
    }

    #[test]
    fn an_empty_list_matches_nothing() {
        let list = names(&[]);
        let worker = worker(both(), &list);
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(worker.latest(), SlowSignals::default());
    }

    #[test]
    fn dropping_the_worker_ends_its_thread() {
        let list = names(&["anydesk.exe"]);
        let worker = worker(both(), &list);
        assert_eq!(worker.wants(), both());
        // The join inside drop returns only when the thread has ended; a hang here fails the test run.
        drop(worker);
    }

    #[test]
    fn nothing_wanted_is_nothing() {
        assert!(!Wants::default().any());
        assert!(both().any());
    }
}
