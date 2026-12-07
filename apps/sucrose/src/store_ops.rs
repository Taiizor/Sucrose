//! The store worker of the service (STOR-01, STOR-02, FMT-05): all store network work of the app runs here, in the service;
//! the Portal reads the cache files and makes no request.
//!
//! The worker is an optional module (D-008): it exists only while store work is queued and ends [`IDLE_END`] after its
//! queue empties, taking with it its HTTP client, the parsed index and the queue. While it lives it holds at most one
//! parsed index; every download streams to disk through `sucrose-http` and never sits whole in memory.
//!
//! What touches the network and the disk is behind [`StoreFetch`], so the queue, the coalescing and the end of the worker
//! are tested with a fake; [`SystemStore`] calls `sucrose-store`.

use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant, SystemTime},
};

use sucrose_http::Client;
use sucrose_ipc::portal::{PortalEvent, StoreIndexSource, StoreIndexView, StoreStageView};
use sucrose_store::{CacheLayout, IndexKind, IndexOutcome, SOFERITY, Stage};

/// How long the worker waits with an empty queue before it ends.
pub const IDLE_END: Duration = Duration::from_secs(30);

/// What the worker does with the network and the cache.
pub trait StoreFetch: Sync {
    /// Reads the index through the cache with the TTL of `hours` (`Portal.StoreDuration`).
    fn refresh(&self, hours: u8) -> IndexOutcome;
}

/// The settings a store job reads when it starts.
#[derive(Debug, Clone)]
pub struct StoreParams {
    /// `Portal.StoreDuration`, in hours.
    pub hours: u8,
    /// `General.UserAgent`; the HTTP client sends it only when it matches the server's pattern.
    pub user_agent: String,
}

/// Builds the steps of a new worker from the user agent.
type Make = dyn Fn(&str) -> Box<dyn StoreFetch> + Send + Sync;

/// Where the worker's answers go (the service sends them to the Portal).
type Report = dyn Fn(PortalEvent) + Send + Sync;

struct State {
    /// Whether a worker thread exists.
    running: bool,
    /// Whether the service is closing: the worker ends after its current job.
    stopping: bool,
    /// How many refresh requests wait for an answer; one fetch answers them all.
    refresh_waiting: u32,
    params: StoreParams,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

fn lock(shared: &Shared) -> MutexGuard<'_, State> {
    shared.state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The store worker as the service holds it: jobs go in, the thread starts when there is work and ends when it is idle.
pub struct StoreWorker {
    shared: Arc<Shared>,
    make: Arc<Make>,
    report: Arc<Report>,
    idle: Duration,
}

impl StoreWorker {
    /// A worker that builds its steps with `make` and sends every answer to `report`. No thread exists yet.
    pub fn new(make: Arc<Make>, report: Arc<Report>) -> Self {
        Self::with_idle(make, report, IDLE_END)
    }

    fn with_idle(make: Arc<Make>, report: Arc<Report>, idle: Duration) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    running: false,
                    stopping: false,
                    refresh_waiting: 0,
                    params: StoreParams {
                        hours: 3,
                        user_agent: String::new(),
                    },
                }),
                wake: Condvar::new(),
            }),
            make,
            report,
            idle,
        }
    }

    /// Asks for the index. A request that arrives while a fetch runs is answered by that fetch.
    pub fn refresh(&self, params: StoreParams) {
        let started = {
            let mut state = lock(&self.shared);
            if state.stopping {
                return;
            }
            state.params = params;
            state.refresh_waiting += 1;
            let started = self.ensure_running(&mut state);
            if !started {
                state.refresh_waiting = 0;
            }
            started
        };
        if started {
            self.shared.wake.notify_all();
        } else {
            (self.report)(PortalEvent::StoreIndex(StoreIndexView {
                stage: StoreStageView::Unknown,
                source: None,
            }));
        }
    }

    /// The service closes: the worker ends after its current job and takes no new work.
    pub fn stop(&self) {
        lock(&self.shared).stopping = true;
        self.shared.wake.notify_all();
    }

    /// Starts the worker thread when none runs; `false` when it cannot start.
    fn ensure_running(&self, state: &mut State) -> bool {
        if state.running {
            return true;
        }
        let shared = Arc::clone(&self.shared);
        let make = Arc::clone(&self.make);
        let report = Arc::clone(&self.report);
        let idle = self.idle;
        let spawned = thread::Builder::new()
            .name("store".to_owned())
            .spawn(move || run(&shared, &*make, &*report, idle));
        match spawned {
            Ok(_) => {
                state.running = true;
                true
            }
            Err(error) => {
                tracing::warn!(%error, "cannot start the store thread");
                false
            }
        }
    }
}

enum Job {
    Refresh { hours: u8 },
    End,
}

/// Marks the worker as gone when its thread panics, so the next job starts a new one. A normal end marks it itself, in
/// the locked step that decides to end (a new worker may already run by the time this thread has dropped its steps).
struct PanicMark<'a>(&'a Shared);

impl Drop for PanicMark<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            lock(self.0).running = false;
        }
    }
}

/// Waits for the next job; ends (and marks the worker as gone, in the same locked step) after `idle` without one.
fn next_job(shared: &Shared, idle: Duration) -> Job {
    let mut state = lock(shared);
    let mut deadline = None;
    loop {
        if state.stopping {
            state.running = false;
            return Job::End;
        }
        if state.refresh_waiting > 0 {
            return Job::Refresh {
                hours: state.params.hours,
            };
        }
        let limit = *deadline.get_or_insert_with(|| Instant::now() + idle);
        let now = Instant::now();
        if now >= limit {
            state.running = false;
            return Job::End;
        }
        state = shared
            .wake
            .wait_timeout(state, limit - now)
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
}

fn run(shared: &Shared, make: &Make, report: &Report, idle: Duration) {
    let _panic_mark = PanicMark(shared);
    tracing::info!("store worker started");
    let user_agent = lock(shared).params.user_agent.clone();
    let fetch = make(&user_agent);
    loop {
        match next_job(shared, idle) {
            Job::End => break,
            Job::Refresh { hours } => {
                let outcome = fetch.refresh(hours);
                let answers = std::mem::take(&mut lock(shared).refresh_waiting);
                let view = view_of(&outcome);
                tracing::info!(
                    stage = %stage_text(outcome.stage),
                    source = %source_text(outcome.shown),
                    fetched = outcome.fetched,
                    "store index"
                );
                for _ in 0..answers.max(1) {
                    report(PortalEvent::StoreIndex(view));
                }
            }
        }
    }
    // The client, the parsed index and the queue go with the worker.
    drop(fetch);
    tracing::info!("store worker stopped");
}

fn view_of(outcome: &IndexOutcome) -> StoreIndexView {
    StoreIndexView {
        stage: match outcome.stage {
            Stage::Full => StoreStageView::Full,
            Stage::Broken => StoreStageView::Broken,
            Stage::Unknown => StoreStageView::Unknown,
        },
        source: outcome.shown.map(|kind| match kind {
            IndexKind::Store => StoreIndexSource::Store,
            IndexKind::Pattern => StoreIndexSource::Pattern,
        }),
    }
}

const fn stage_text(stage: Stage) -> &'static str {
    match stage {
        Stage::Full => "Full",
        Stage::Broken => "Broken",
        Stage::Unknown => "Unknown",
    }
}

const fn source_text(shown: Option<IndexKind>) -> &'static str {
    match shown {
        Some(IndexKind::Store) => "Store",
        Some(IndexKind::Pattern) => "Pattern",
        None => "none",
    }
}

/// The real steps: one HTTP client of `sucrose-http` and the legacy `Cache/Store` layout under the data folder.
pub struct SystemStore {
    client: Client,
    layout: Option<CacheLayout>,
}

impl SystemStore {
    /// The real steps; `user_agent` is `General.UserAgent` (the client sends it only when it matches the server pattern).
    pub fn new(user_agent: &str) -> Self {
        Self {
            client: Client::new(Some(user_agent)),
            layout: sucrose_core::paths::cache_dir().map(|dir| CacheLayout::new(&dir)),
        }
    }
}

impl StoreFetch for SystemStore {
    fn refresh(&self, hours: u8) -> IndexOutcome {
        match &self.layout {
            Some(layout) => sucrose_store::fetch_index(&self.client, SOFERITY, layout, hours, SystemTime::now()),
            None => {
                tracing::warn!("no data folder, so the store cannot be cached");
                IndexOutcome {
                    stage: Stage::Unknown,
                    shown: None,
                    fetched: false,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        atomic::{AtomicU32, Ordering},
        mpsc,
    };

    use super::*;

    #[derive(Default)]
    struct Counters {
        makes: AtomicU32,
        drops: AtomicU32,
        refreshes: AtomicU32,
    }

    /// A refresh that waits: it says it started and then blocks until the test lets it go.
    struct Gate {
        started: Mutex<mpsc::Sender<()>>,
        release: Mutex<mpsc::Receiver<()>>,
    }

    struct Fake {
        counters: Arc<Counters>,
        gate: Option<Arc<Gate>>,
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            self.counters.drops.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl StoreFetch for Fake {
        fn refresh(&self, _hours: u8) -> IndexOutcome {
            self.counters.refreshes.fetch_add(1, Ordering::SeqCst);
            if let Some(gate) = &self.gate {
                gate.started
                    .lock()
                    .expect("started")
                    .send(())
                    .expect("the test listens");
                gate.release
                    .lock()
                    .expect("release")
                    .recv_timeout(Duration::from_secs(10))
                    .expect("the test lets the refresh go");
            }
            IndexOutcome {
                stage: Stage::Full,
                shown: Some(IndexKind::Pattern),
                fetched: true,
            }
        }
    }

    struct Rig {
        worker: StoreWorker,
        counters: Arc<Counters>,
        events: Arc<Mutex<Vec<PortalEvent>>>,
    }

    fn params() -> StoreParams {
        StoreParams {
            hours: 3,
            user_agent: String::new(),
        }
    }

    fn rig(idle: Duration, gate: Option<Arc<Gate>>) -> Rig {
        let counters = Arc::new(Counters::default());
        let events = Arc::new(Mutex::new(Vec::new()));
        let made = Arc::clone(&counters);
        let make: Arc<Make> = Arc::new(move |_| {
            made.makes.fetch_add(1, Ordering::SeqCst);
            Box::new(Fake {
                counters: Arc::clone(&made),
                gate: gate.clone(),
            })
        });
        let seen = Arc::clone(&events);
        let report: Arc<Report> = Arc::new(move |event| seen.lock().expect("events").push(event));
        Rig {
            worker: StoreWorker::with_idle(make, report, idle),
            counters,
            events,
        }
    }

    fn wait_until(what: &str, condition: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !condition() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn index_events(rig: &Rig) -> usize {
        rig.events
            .lock()
            .expect("events")
            .iter()
            .filter(|event| matches!(event, PortalEvent::StoreIndex(_)))
            .count()
    }

    #[test]
    fn store_ops_refreshes_coalesce_into_one_fetch() {
        let (started_tx, started) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        let gate = Arc::new(Gate {
            started: Mutex::new(started_tx),
            release: Mutex::new(release_rx),
        });
        let rig = rig(Duration::from_secs(30), Some(gate));

        rig.worker.refresh(params());
        started
            .recv_timeout(Duration::from_secs(10))
            .expect("the fetch started");
        // This one arrives while the fetch runs.
        rig.worker.refresh(params());
        release.send(()).expect("let the fetch go");

        wait_until("both answers", || index_events(&rig) == 2);
        thread::sleep(Duration::from_millis(100));
        assert_eq!(index_events(&rig), 2, "two requests, two answers, no third");
        assert_eq!(rig.counters.refreshes.load(Ordering::SeqCst), 1, "one fetch");
        assert!(rig.events.lock().expect("events").iter().all(|event| {
            *event
                == PortalEvent::StoreIndex(StoreIndexView {
                    stage: StoreStageView::Full,
                    source: Some(StoreIndexSource::Pattern),
                })
        }));
        rig.worker.stop();
    }

    #[test]
    fn store_ops_worker_ends_when_idle() {
        let rig = rig(Duration::from_millis(60), None);

        rig.worker.refresh(params());
        wait_until("the answer", || index_events(&rig) == 1);
        wait_until("the worker to end", || rig.counters.drops.load(Ordering::SeqCst) == 1);
        assert!(
            !lock(&rig.worker.shared).running,
            "no worker thread is marked as running"
        );

        // A new job starts a new worker.
        rig.worker.refresh(params());
        wait_until("the second answer", || index_events(&rig) == 2);
        assert_eq!(rig.counters.makes.load(Ordering::SeqCst), 2);
        wait_until("the second worker to end", || {
            rig.counters.drops.load(Ordering::SeqCst) == 2
        });
    }

    #[test]
    fn store_ops_a_stopped_worker_takes_no_new_work() {
        let rig = rig(Duration::from_secs(30), None);
        rig.worker.refresh(params());
        wait_until("the answer", || index_events(&rig) == 1);

        rig.worker.stop();
        wait_until("the worker to end", || rig.counters.drops.load(Ordering::SeqCst) == 1);
        rig.worker.refresh(params());
        thread::sleep(Duration::from_millis(100));

        assert_eq!(index_events(&rig), 1);
        assert_eq!(rig.counters.makes.load(Ordering::SeqCst), 1);
    }
}
