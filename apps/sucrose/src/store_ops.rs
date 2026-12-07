//! The store worker of the service (STOR-01, STOR-02, FMT-05): all store network work of the app runs here, in the service;
//! the Portal reads the cache files and makes no request.
//!
//! The worker is an optional module (D-008): it exists only while store work is queued and ends [`IDLE_END`] after its
//! queue empties, taking with it its HTTP client, the parsed index and the queue. While it lives it holds at most one
//! parsed index (from a file capped at 16 MiB), at most [`MAX_QUEUED_CARDS`] queued card refs (the oldest dropped first;
//! the Portal asks again for what it shows) and at most [`CARD_PARALLEL`] card fetches at once; every download streams to
//! disk through `sucrose-http` and never sits whole in memory.
//!
//! What touches the network and the disk is behind [`StoreFetch`], so the queue, the coalescing and the end of the worker
//! are tested with a fake; [`SystemStore`] calls `sucrose-store`.

use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant, SystemTime},
};

use sucrose_http::Client;
use sucrose_ipc::portal::{
    MAX_STORE_CARDS, MAX_STORE_NAME, PortalEvent, StoreCardRef, StoreIndexSource, StoreIndexView, StoreStageView,
};
use sucrose_store::{CacheLayout, CardOutcome, IndexKind, IndexOutcome, SOFERITY, Stage, StoreIndex, WallpaperEntry};

/// The most card refs the worker keeps queued; when more arrive the oldest are dropped.
pub const MAX_QUEUED_CARDS: usize = 200;

/// How long the worker waits with an empty queue before it ends.
pub const IDLE_END: Duration = Duration::from_secs(30);

/// The most card fetches that run at once.
const CARD_PARALLEL: usize = 4;

/// What the worker does with the network and the cache.
pub trait StoreFetch: Sync {
    /// Reads the index through the cache with the TTL of `hours` (`Portal.StoreDuration`).
    fn refresh(&self, hours: u8) -> IndexOutcome;

    /// Parses the cached index file of `kind`; `None` when it is missing or not an index.
    fn load_index(&self, kind: IndexKind) -> Option<StoreIndex>;

    /// Fills the cache folder of one card unless it is fresh.
    fn card(&self, category: &str, wallpaper: &WallpaperEntry, hours: u8) -> Result<CardOutcome, Stage>;

    /// Makes the hover preview of one wallpaper available in `Cache/Store/Temporary` unless a fresh one is there.
    fn preview(&self, category: &str, wallpaper: &WallpaperEntry, hours: u8) -> Result<PathBuf, Stage>;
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
    /// The cards waiting to be fetched, oldest first.
    queue: VecDeque<StoreCardRef>,
    /// The cards being fetched now, so a card is not queued twice.
    in_flight: Vec<StoreCardRef>,
    /// The preview that waits for its turn: one only, a newer request replaces it.
    preview: Option<StoreCardRef>,
    /// The index the last refresh showed; one byte that outlives the worker.
    shown: Option<IndexKind>,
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
                    queue: VecDeque::new(),
                    in_flight: Vec::new(),
                    preview: None,
                    shown: None,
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

    /// Queues cards to be filled. A card already queued or being fetched is not queued twice; beyond
    /// [`MAX_QUEUED_CARDS`] the oldest are dropped.
    pub fn cards(&self, cards: Vec<StoreCardRef>, params: StoreParams) {
        let refused = {
            let mut state = lock(&self.shared);
            if state.stopping {
                return;
            }
            state.params = params;
            let dropped = enqueue(&mut state, cards);
            if dropped > 0 {
                tracing::debug!(dropped, "the store card queue is full, the oldest cards were dropped");
            }
            if self.ensure_running(&mut state) {
                Vec::new()
            } else {
                state.queue.drain(..).collect()
            }
        };
        if refused.is_empty() {
            self.shared.wake.notify_all();
        }
        for card in refused {
            (self.report)(PortalEvent::StoreCard { card, ready: false });
        }
    }

    /// Queues the preview of one card. Only one preview waits at a time: a newer request replaces one that has not started
    /// (the Portal has moved on to another card), and one that runs is finished (its file stays in the cache).
    pub fn preview(&self, card: StoreCardRef, params: StoreParams) {
        let refused = {
            let mut state = lock(&self.shared);
            if state.stopping {
                return;
            }
            state.params = params;
            if let Some(replaced) = state.preview.replace(card) {
                tracing::debug!(category = %replaced.category, key = %replaced.key, "a store preview was replaced by a newer one");
            }
            if self.ensure_running(&mut state) {
                None
            } else {
                state.preview.take()
            }
        };
        match refused {
            None => self.shared.wake.notify_all(),
            Some(card) => (self.report)(PortalEvent::StorePreview { card, ready: false }),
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

/// The cards of one request the service takes: names longer than [`MAX_STORE_NAME`] are refused and at most
/// [`MAX_STORE_CARDS`] are kept, in the order sent; what is cut is logged.
pub fn take_cards(cards: Vec<StoreCardRef>) -> Vec<StoreCardRef> {
    let sent = cards.len();
    let kept: Vec<StoreCardRef> = cards
        .into_iter()
        .filter(|card| card.category.len() <= MAX_STORE_NAME && card.key.len() <= MAX_STORE_NAME)
        .take(MAX_STORE_CARDS)
        .collect();
    if kept.len() < sent {
        tracing::debug!(sent, kept = kept.len(), "a store card request was cut");
    }
    kept
}

/// The card of a preview request when its names are not longer than the service accepts ([`MAX_STORE_NAME`] bytes).
pub fn take_preview(card: StoreCardRef) -> Option<StoreCardRef> {
    (card.category.len() <= MAX_STORE_NAME && card.key.len() <= MAX_STORE_NAME).then_some(card)
}

/// Queues the cards that are neither queued nor in flight and cuts the queue to [`MAX_QUEUED_CARDS`], oldest first.
/// Returns how many were dropped.
fn enqueue(state: &mut State, cards: Vec<StoreCardRef>) -> usize {
    for card in cards {
        if !state.queue.contains(&card) && !state.in_flight.contains(&card) {
            state.queue.push_back(card);
        }
    }
    let dropped = state.queue.len().saturating_sub(MAX_QUEUED_CARDS);
    state.queue.drain(..dropped);
    dropped
}

enum Job {
    Refresh {
        hours: u8,
    },
    Cards {
        cards: Vec<StoreCardRef>,
        hours: u8,
        shown: Option<IndexKind>,
    },
    Preview {
        card: StoreCardRef,
        hours: u8,
        shown: Option<IndexKind>,
    },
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
        // A hover waits for a person: its preview goes before the cards of the page.
        if let Some(card) = state.preview.take() {
            return Job::Preview {
                card,
                hours: state.params.hours,
                shown: state.shown,
            };
        }
        if !state.queue.is_empty() {
            let count = state.queue.len().min(CARD_PARALLEL);
            let cards: Vec<StoreCardRef> = state.queue.drain(..count).collect();
            state.in_flight.extend(cards.iter().cloned());
            return Job::Cards {
                cards,
                hours: state.params.hours,
                shown: state.shown,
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
    // The one parsed index; parsed on the first card job after a refresh and dropped with the worker.
    let mut index: Option<StoreIndex> = None;
    loop {
        match next_job(shared, idle) {
            Job::End => break,
            Job::Refresh { hours } => {
                let outcome = fetch.refresh(hours);
                index = None;
                let answers = {
                    let mut state = lock(shared);
                    state.shown = outcome.shown;
                    std::mem::take(&mut state.refresh_waiting)
                };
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
            Job::Preview { card, hours, shown } => {
                if index.is_none() {
                    index = load_shown(&*fetch, shown);
                }
                let ready = index
                    .as_ref()
                    .and_then(|index| index.find(&card.category, &card.key))
                    .is_some_and(|wallpaper| fetch.preview(&card.category, wallpaper, hours).is_ok());
                tracing::debug!(category = %card.category, key = %card.key, ready, "store preview");
                report(PortalEvent::StorePreview { card, ready });
            }
            Job::Cards { cards, hours, shown } => {
                if index.is_none() {
                    index = load_shown(&*fetch, shown);
                }
                let results = fetch_batch(&*fetch, index.as_ref(), &cards, hours);
                lock(shared).in_flight.retain(|card| !cards.contains(card));
                for (card, result) in cards.into_iter().zip(results) {
                    tracing::debug!(
                        category = %card.category,
                        key = %card.key,
                        ready = result.ready,
                        fetched = result.fetched,
                        "store card"
                    );
                    report(PortalEvent::StoreCard {
                        card,
                        ready: result.ready,
                    });
                }
            }
        }
    }
    // The client, the parsed index and the queue go with the worker.
    drop(index);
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

/// Parses the index the last refresh showed; with no refresh yet (a worker that started after an idle end) the Pattern
/// list when it is valid, else the Store list.
fn load_shown(fetch: &dyn StoreFetch, shown: Option<IndexKind>) -> Option<StoreIndex> {
    match shown {
        Some(kind) => fetch.load_index(kind),
        None => fetch
            .load_index(IndexKind::Pattern)
            .or_else(|| fetch.load_index(IndexKind::Store)),
    }
}

#[derive(Clone, Copy)]
struct CardResult {
    ready: bool,
    fetched: bool,
}

/// Fetches one batch (at most [`CARD_PARALLEL`] cards) side by side and waits for all of them.
fn fetch_batch(
    fetch: &dyn StoreFetch,
    index: Option<&StoreIndex>,
    cards: &[StoreCardRef],
    hours: u8,
) -> Vec<CardResult> {
    let one = |card: &StoreCardRef| -> CardResult {
        let wallpaper = index.and_then(|index| index.find(&card.category, &card.key));
        let Some(wallpaper) = wallpaper else {
            return CardResult {
                ready: false,
                fetched: false,
            };
        };
        match fetch.card(&card.category, wallpaper, hours) {
            Ok(outcome) => CardResult {
                ready: true,
                fetched: outcome.fetched,
            },
            Err(_) => CardResult {
                ready: false,
                fetched: false,
            },
        }
    };
    if let [card] = cards {
        return vec![one(card)];
    }
    thread::scope(|scope| {
        let spawned: Vec<_> = cards
            .iter()
            .map(|card| {
                let handle = thread::Builder::new()
                    .name("store-card".to_owned())
                    .spawn_scoped(scope, || one(card));
                (card, handle)
            })
            .collect();
        spawned
            .into_iter()
            .map(|(card, handle)| match handle {
                Ok(handle) => handle.join().unwrap_or_else(|_| {
                    tracing::error!("a store card fetch panicked");
                    CardResult {
                        ready: false,
                        fetched: false,
                    }
                }),
                Err(error) => {
                    tracing::warn!(%error, "cannot start a store card thread");
                    one(card)
                }
            })
            .collect()
    })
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

    fn load_index(&self, kind: IndexKind) -> Option<StoreIndex> {
        let layout = self.layout.as_ref()?;
        match sucrose_store::read_index(&layout.index_file(kind)) {
            Ok(index) => Some(index),
            Err(error) => {
                tracing::warn!(%error, "the cached store index could not be read");
                None
            }
        }
    }

    fn card(&self, category: &str, wallpaper: &WallpaperEntry, hours: u8) -> Result<CardOutcome, Stage> {
        let layout = self.layout.as_ref().ok_or(Stage::Unknown)?;
        sucrose_store::fetch_card(
            &self.client,
            SOFERITY,
            layout,
            category,
            wallpaper,
            hours,
            SystemTime::now(),
        )
    }

    fn preview(&self, category: &str, wallpaper: &WallpaperEntry, hours: u8) -> Result<PathBuf, Stage> {
        let layout = self.layout.as_ref().ok_or(Stage::Unknown)?;
        sucrose_store::fetch_preview(
            &self.client,
            SOFERITY,
            layout,
            category,
            wallpaper,
            hours,
            SystemTime::now(),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeSet,
        sync::{
            atomic::{AtomicU32, Ordering},
            mpsc,
        },
    };

    use sucrose_store::CategoryEntry;

    use super::*;

    #[derive(Default)]
    struct Counters {
        makes: AtomicU32,
        drops: AtomicU32,
        refreshes: AtomicU32,
        loads: AtomicU32,
        active: AtomicU32,
        max_active: AtomicU32,
        fetched_cards: Mutex<Vec<String>>,
        previews: Mutex<Vec<String>>,
    }

    /// A refresh that waits: it says it started and then blocks until the test lets it go.
    struct Gate {
        started: Mutex<mpsc::Sender<()>>,
        release: Mutex<mpsc::Receiver<()>>,
    }

    struct Fake {
        counters: Arc<Counters>,
        gate: Option<Arc<Gate>>,
        cards: usize,
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            self.counters.drops.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn wallpaper(key: String) -> WallpaperEntry {
        WallpaperEntry {
            key,
            size: 0,
            adult: false,
            live: "preview.gif".to_owned(),
            cover: "thumbnail.jpg".to_owned(),
            source: "src/C".to_owned(),
            pattern: None,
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

        fn load_index(&self, _kind: IndexKind) -> Option<StoreIndex> {
            self.counters.loads.fetch_add(1, Ordering::SeqCst);
            Some(StoreIndex {
                categories: vec![CategoryEntry {
                    key: "C".to_owned(),
                    wallpapers: (0..self.cards).map(|number| wallpaper(format!("k{number}"))).collect(),
                }],
            })
        }

        fn card(&self, _category: &str, wallpaper: &WallpaperEntry, _hours: u8) -> Result<CardOutcome, Stage> {
            let active = self.counters.active.fetch_add(1, Ordering::SeqCst) + 1;
            self.counters.max_active.fetch_max(active, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(40));
            self.counters.active.fetch_sub(1, Ordering::SeqCst);
            self.counters
                .fetched_cards
                .lock()
                .expect("cards")
                .push(wallpaper.key.clone());
            Ok(CardOutcome { fetched: true })
        }

        fn preview(&self, _category: &str, wallpaper: &WallpaperEntry, _hours: u8) -> Result<PathBuf, Stage> {
            self.counters
                .previews
                .lock()
                .expect("previews")
                .push(wallpaper.key.clone());
            Ok(PathBuf::from(format!("Preview-{}", wallpaper.key)))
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

    fn rig(idle: Duration, gate: Option<Arc<Gate>>, cards: usize) -> Rig {
        let counters = Arc::new(Counters::default());
        let events = Arc::new(Mutex::new(Vec::new()));
        let made = Arc::clone(&counters);
        let make: Arc<Make> = Arc::new(move |_| {
            made.makes.fetch_add(1, Ordering::SeqCst);
            Box::new(Fake {
                counters: Arc::clone(&made),
                gate: gate.clone(),
                cards,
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

    fn refs(range: std::ops::Range<usize>) -> Vec<StoreCardRef> {
        range
            .map(|number| StoreCardRef {
                category: "C".to_owned(),
                key: format!("k{number}"),
            })
            .collect()
    }

    fn card_events(rig: &Rig) -> Vec<(String, bool)> {
        rig.events
            .lock()
            .expect("events")
            .iter()
            .filter_map(|event| match event {
                PortalEvent::StoreCard { card, ready } => Some((card.key.clone(), *ready)),
                _ => None,
            })
            .collect()
    }

    fn preview_events(rig: &Rig) -> Vec<(String, bool)> {
        rig.events
            .lock()
            .expect("events")
            .iter()
            .filter_map(|event| match event {
                PortalEvent::StorePreview { card, ready } => Some((card.key.clone(), *ready)),
                _ => None,
            })
            .collect()
    }

    fn index_events(rig: &Rig) -> usize {
        rig.events
            .lock()
            .expect("events")
            .iter()
            .filter(|event| matches!(event, PortalEvent::StoreIndex(_)))
            .count()
    }

    fn gate() -> (Arc<Gate>, mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (started, started_rx) = mpsc::channel();
        let (release_tx, release) = mpsc::channel();
        (
            Arc::new(Gate {
                started: Mutex::new(started),
                release: Mutex::new(release),
            }),
            started_rx,
            release_tx,
        )
    }

    #[test]
    fn store_ops_refreshes_coalesce_into_one_fetch() {
        let (gate, started, release) = gate();
        let rig = rig(Duration::from_secs(30), Some(gate), 0);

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
        let rig = rig(Duration::from_millis(60), None, 0);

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
    fn store_ops_cards_are_fetched_at_most_four_at_once_and_once_each() {
        let rig = rig(Duration::from_secs(30), None, 12);

        // The first four are named twice in one request.
        let mut cards = refs(0..12);
        cards.extend(refs(0..4));
        rig.worker.cards(cards, params());

        wait_until("twelve answers", || card_events(&rig).len() == 12);
        thread::sleep(Duration::from_millis(100));
        let answered = card_events(&rig);
        assert_eq!(answered.len(), 12, "a card named twice is answered once");
        assert!(answered.iter().all(|(_, ready)| *ready));
        let fetched: BTreeSet<String> = rig
            .counters
            .fetched_cards
            .lock()
            .expect("cards")
            .iter()
            .cloned()
            .collect();
        assert_eq!(rig.counters.fetched_cards.lock().expect("cards").len(), 12, "once each");
        assert_eq!(fetched.len(), 12);
        let most = rig.counters.max_active.load(Ordering::SeqCst);
        assert!((2..=CARD_PARALLEL as u32).contains(&most), "{most} fetches ran at once");
        assert_eq!(rig.counters.loads.load(Ordering::SeqCst), 1, "the index is parsed once");
        rig.worker.stop();
    }

    #[test]
    fn store_ops_card_queue_is_bounded() {
        let (gate, started, release) = gate();
        let rig = rig(Duration::from_secs(30), Some(gate), 300);
        // The worker is busy with a refresh, so nothing leaves the queue while the cards arrive.
        rig.worker.refresh(params());
        started
            .recv_timeout(Duration::from_secs(10))
            .expect("the fetch started");

        rig.worker.cards(refs(0..300), params());
        assert_eq!(lock(&rig.worker.shared).queue.len(), MAX_QUEUED_CARDS);
        release.send(()).expect("let the fetch go");

        wait_until("the queued cards", || card_events(&rig).len() == MAX_QUEUED_CARDS);
        thread::sleep(Duration::from_millis(100));
        let answered: BTreeSet<String> = card_events(&rig).into_iter().map(|(key, _)| key).collect();
        let newest: BTreeSet<String> = (100..300).map(|number| format!("k{number}")).collect();
        assert_eq!(answered, newest, "the oldest hundred were dropped, the newest kept");
        rig.worker.stop();
    }

    #[test]
    fn store_ops_worker_drops_the_index_when_it_ends() {
        let rig = rig(Duration::from_millis(80), None, 3);

        rig.worker.cards(refs(0..3), params());
        wait_until("three answers", || card_events(&rig).len() == 3);
        assert_eq!(rig.counters.loads.load(Ordering::SeqCst), 1);
        wait_until("the worker to end", || rig.counters.drops.load(Ordering::SeqCst) == 1);

        // Nothing is held after the end: the next job builds the steps again and parses the index again.
        rig.worker.cards(refs(0..3), params());
        wait_until("six answers", || card_events(&rig).len() == 6);
        assert_eq!(rig.counters.makes.load(Ordering::SeqCst), 2);
        assert_eq!(rig.counters.loads.load(Ordering::SeqCst), 2);
        wait_until("the second worker to end", || {
            rig.counters.drops.load(Ordering::SeqCst) == 2
        });
    }

    #[test]
    fn store_ops_a_card_the_index_does_not_list_is_not_ready() {
        let rig = rig(Duration::from_secs(30), None, 2);

        rig.worker.cards(
            vec![
                StoreCardRef {
                    category: "C".to_owned(),
                    key: "k1".to_owned(),
                },
                StoreCardRef {
                    category: "C".to_owned(),
                    key: "missing".to_owned(),
                },
                StoreCardRef {
                    category: "Other".to_owned(),
                    key: "k0".to_owned(),
                },
            ],
            params(),
        );

        wait_until("three answers", || card_events(&rig).len() == 3);
        let mut answered = card_events(&rig);
        answered.sort();
        assert_eq!(
            answered,
            [
                ("k0".to_owned(), false),
                ("k1".to_owned(), true),
                ("missing".to_owned(), false)
            ]
        );
        rig.worker.stop();
    }

    #[test]
    fn store_ops_a_request_is_cut_to_a_hundred_cards_with_names_of_bounded_length() {
        let taken = take_cards(refs(0..150));
        assert_eq!(taken, refs(0..MAX_STORE_CARDS));
        let long = StoreCardRef {
            category: "C".repeat(MAX_STORE_NAME + 1),
            key: "k".to_owned(),
        };
        let mut mixed = refs(0..2);
        mixed.insert(1, long);
        assert_eq!(
            take_cards(mixed),
            refs(0..2),
            "a card with a name that is too long is refused"
        );
    }

    #[test]
    fn store_ops_a_newer_preview_replaces_one_that_waits() {
        let (gate, started, release) = gate();
        let rig = rig(Duration::from_secs(30), Some(gate), 3);
        // The worker is busy with a refresh, so the previews wait.
        rig.worker.refresh(params());
        started
            .recv_timeout(Duration::from_secs(10))
            .expect("the fetch started");

        rig.worker.preview(refs(0..1).remove(0), params());
        rig.worker.preview(refs(1..2).remove(0), params());
        release.send(()).expect("let the fetch go");

        wait_until("the preview answer", || preview_events(&rig).len() == 1);
        thread::sleep(Duration::from_millis(100));
        assert_eq!(
            preview_events(&rig),
            [("k1".to_owned(), true)],
            "only the newest was fetched"
        );
        assert_eq!(*rig.counters.previews.lock().expect("previews"), ["k1"]);
        rig.worker.stop();
    }

    #[test]
    fn store_ops_a_preview_of_a_card_the_index_does_not_list_is_not_ready() {
        let rig = rig(Duration::from_secs(30), None, 1);
        rig.worker.preview(
            StoreCardRef {
                category: "C".to_owned(),
                key: "missing".to_owned(),
            },
            params(),
        );
        wait_until("the answer", || preview_events(&rig).len() == 1);
        assert_eq!(preview_events(&rig), [("missing".to_owned(), false)]);
        assert!(rig.counters.previews.lock().expect("previews").is_empty());
        rig.worker.stop();
    }

    #[test]
    fn store_ops_a_preview_goes_before_the_cards_that_wait() {
        let (gate, started, release) = gate();
        let rig = rig(Duration::from_secs(30), Some(gate), 8);
        rig.worker.refresh(params());
        started
            .recv_timeout(Duration::from_secs(10))
            .expect("the fetch started");
        rig.worker.cards(refs(0..8), params());
        rig.worker.preview(refs(5..6).remove(0), params());
        release.send(()).expect("let the fetch go");

        wait_until("all answers", || {
            card_events(&rig).len() == 8 && preview_events(&rig).len() == 1
        });
        let order: Vec<&'static str> = rig
            .events
            .lock()
            .expect("events")
            .iter()
            .filter_map(|event| match event {
                PortalEvent::StorePreview { .. } => Some("preview"),
                PortalEvent::StoreCard { .. } => Some("card"),
                _ => None,
            })
            .collect();
        assert_eq!(
            order.first(),
            Some(&"preview"),
            "the preview answers before the first card"
        );
        rig.worker.stop();
    }

    #[test]
    fn store_ops_a_preview_request_with_a_name_that_is_too_long_is_refused() {
        let long = StoreCardRef {
            category: "C".repeat(MAX_STORE_NAME + 1),
            key: "k".to_owned(),
        };
        assert!(take_preview(long).is_none());
        assert!(take_preview(refs(0..1).remove(0)).is_some());
    }

    #[test]
    fn store_ops_a_stopped_worker_takes_no_new_work() {
        let rig = rig(Duration::from_secs(30), None, 1);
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
