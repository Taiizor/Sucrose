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
//!
//! An install (STOR-04) runs on a thread of its own, at most [`MAX_INSTALLS`] at once and the rest waiting in order (at most
//! [`MAX_WAITING_INSTALLS`]), so the minutes a large theme takes never stop the cards and the previews of the page; the
//! worker stays alive while an install runs. Before an install starts while no other runs, [`clean_leftovers`] clears what an
//! interrupted install left. [`install_theme`] is the whole install: before anything is downloaded it sends the legacy Download
//! post when `General.TelemetryData` is on (SVC-06, D-32; the post never fails or holds the install beyond its own timeouts), then it
//! stages the download in `Cache/Store/Temporary/<key>` and the library's `<key>.tmp` folder, and every failure removes both,
//! so the library holds a theme only when it is whole, checked and marked.
//!
//! A settled search of the Portal (SVC-06, D-32) is the Search post: [`StoreWorker::search`] queues it, only while
//! `General.TelemetryData` is on (with it off nothing is built, queued or sent and the worker is not started for it), and the
//! worker sends it between its other jobs. At most [`MAX_WAITING_SEARCHES`] wait; the post is never retried and the text is never logged.
//!
//! A theme report (STOR-05, D-020) is [`StoreWorker::report`]: the person's click on Send Report. The worker asks the server whether
//! this identity may report (the check creates the identity's record on the server), then posts the legacy report, and tells the
//! dialog each step. One report is queued or running at a time; another one is refused and logged. A report is checked against the
//! server's limits before the check is made, never retried, and its email and notes are never logged.

use std::{
    collections::VecDeque,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant, SystemTime},
};

use sucrose_core::{
    library::{Compatibility, STAGING_SUFFIX, check_theme},
    store_marker::{STORE_MARKER, StoreMarker, now_iso, write_marker},
    theme::{SucroseInfo, read_info},
    version::app_version,
};
use sucrose_http::{
    Client, ErrorKind, HttpError,
    soferity::{
        self, DownloadPostError, DownloadTelemetry, ReportPayload, ReportPostError, SearchPostError, SearchTelemetry,
    },
};
use sucrose_ipc::portal::{
    MAX_STORE_CARDS, MAX_STORE_NAME, PortalEvent, ReportReasonView, ReportStateView, SearchPageView, StoreCardRef,
    StoreIndexSource, StoreIndexView, StoreInstallFailure, StoreInstallView, StoreStageView,
};
use sucrose_store::{
    CacheLayout, CardOutcome, IndexKind, IndexOutcome, SOFERITY, Stage, StoreIndex, WallpaperEntry,
    install::{InstallError, KEY_LENGTH, download_theme, install_key},
};

use sucrose_config::model::Settings;

use crate::{
    busy::{BusyCount, BusyHold},
    library_ops::copy_tree,
    privacy, telemetry,
    theme_ops::CREATE_MARKER,
};

/// The most card refs the worker keeps queued; when more arrive the oldest are dropped.
pub const MAX_QUEUED_CARDS: usize = 200;

/// How long the worker waits with an empty queue before it ends.
pub const IDLE_END: Duration = Duration::from_secs(30);

/// The most card fetches that run at once.
const CARD_PARALLEL: usize = 4;

/// The most installs that run at once (UI-SPEC "Store install"); the rest wait in order.
pub const MAX_INSTALLS: usize = 3;

/// The most installs that wait for a turn; a request beyond that ends Failed, so the service's install memory stays bounded.
pub const MAX_WAITING_INSTALLS: usize = 100;

/// The most Search posts that wait for the worker; one is queued per settled search, so a fast typist cannot grow the queue: the
/// oldest is dropped beyond this.
pub const MAX_WAITING_SEARCHES: usize = 8;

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

    /// `Cache/Store/Temporary`, where installs download; `None` when the app has no data folder.
    fn temporary_dir(&self) -> Option<PathBuf>;

    /// The card's cached `SucroseInfo.json`; `None` when it is not there or not valid.
    fn card_info(&self, category: &str, wallpaper: &WallpaperEntry) -> Option<SucroseInfo>;

    /// Moves a folder of the library to the OS recycle bin; the error is a sentence for the log, never a path.
    fn recycle(&self, path: &Path) -> Result<(), String>;

    /// Lists and downloads the theme of `wallpaper` into `dest`, reporting a percent as it goes; returns the bytes written.
    fn download(
        &self,
        wallpaper: &WallpaperEntry,
        dest: &Path,
        progress: &mut dyn FnMut(u8),
    ) -> Result<u64, InstallError>;

    /// Sends the legacy Download post of an install with the installation ID `identity` (D-43) and returns the status the server answered.
    /// The caller has checked the setting; this only sends.
    fn post_download(&self, payload: &DownloadTelemetry, identity: &str) -> Result<u16, DownloadPostError>;

    /// Sends the legacy Search post of a settled search with the installation ID `identity` (D-43) and returns the status the server
    /// answered. The caller has checked the setting and the payload; this only sends.
    fn post_search(&self, payload: &SearchTelemetry, identity: &str) -> Result<u16, SearchPostError>;

    /// Asks the server whether the installation ID `identity` may report now (the legacy check) and returns the status it answered. Only a person's
    /// click on Send Report reaches this: the check creates the identity's record on the server.
    fn check_report(&self, identity: &str) -> Result<u16, ReportPostError>;

    /// Sends the legacy report with the installation ID `identity` (D-43) and returns the status the server answered. The caller has
    /// checked the payload; this only sends.
    fn post_report(&self, payload: &ReportPayload, identity: &str) -> Result<u16, ReportPostError>;
}

/// The settings a store job reads when it starts.
#[derive(Debug, Clone)]
pub struct StoreParams {
    /// `Portal.StoreDuration`, in hours.
    pub hours: u8,
    /// `General.UserAgent`; the HTTP client sends it only when it matches the server's pattern.
    pub user_agent: String,
    /// `General.TelemetryData`: an install sends its Download post only when this is on (D-024). The install takes the value
    /// from the request that queued it, so a later request cannot change what an earlier click does.
    pub telemetry: bool,
    /// `General.ConsentAnswered`: false until the person has answered the consent question (D-42), so the logs can tell "asked
    /// nothing yet" from "switched off".
    pub consent_answered: bool,
    /// `General.InstallationId` (D-43): the identity of every post this request leads to. It is read when the request is
    /// accepted, so a new ID applies from the next request. Never logged.
    pub identity: String,
}

impl StoreParams {
    /// The parameters of a request accepted now: `telemetry` is the one consent gate ([`privacy::may_send_statistics`]).
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            hours: settings.portal.store_duration,
            user_agent: settings.general.user_agent.clone(),
            telemetry: privacy::may_send_statistics(settings),
            consent_answered: settings.general.consent_answered,
            identity: settings.general.installation_id.clone(),
        }
    }
}

/// Builds the steps of a new worker from the user agent.
type Make = dyn Fn(&str) -> Box<dyn StoreFetch> + Send + Sync;

/// Where the worker's answers go (the service sends them to the Portal). A job's last answer comes with the job's hold: the worker
/// counts as busy until the service has handled that answer ([`crate::busy`]); the answers before it come with none.
type Report = dyn Fn(PortalEvent, Option<BusyHold>) + Send + Sync;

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
    /// The Search posts that wait for their turn, oldest first (at most [`MAX_WAITING_SEARCHES`]).
    searches: VecDeque<SearchJob>,
    /// The report that waits for its turn.
    report: Option<ReportRequest>,
    /// Whether a report is queued or runs: a second one is refused until the first ends.
    reporting: bool,
    /// The installs that wait for their turn, oldest first.
    installs: VecDeque<InstallRequest>,
    /// The cards being installed now (at most [`MAX_INSTALLS`]); the worker does not end while there is one. An install's card
    /// leaves before the Portal hears how it ended, so a second click on it is taken again.
    installing: Vec<StoreCardRef>,
    params: StoreParams,
}

/// An install the Portal asked for: the card and the library folder the settings named when it asked.
struct InstallRequest {
    card: StoreCardRef,
    library: PathBuf,
    /// The settings the click was accepted with: the consent gate and the installation ID of its Download post (D-42, D-43).
    params: StoreParams,
}

/// A Search post that waits for its turn, with the installation ID of the request that queued it.
struct SearchJob {
    payload: SearchTelemetry,
    identity: String,
}

/// A report the person sent: the card, the reason and the person's own words.
struct ReportRequest {
    card: StoreCardRef,
    reason: ReportReasonView,
    email: String,
    notes: String,
    /// `General.InstallationId` when the click was accepted. A report is the person's own action, so it is not gated by the
    /// consent answer (D-42).
    identity: String,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    /// The jobs (a fetch, a preview, a search, a report, an install) taken from the lists above whose last answer the service has
    /// not handled yet. A job's hold is taken in the locked step that takes it from its list.
    busy: BusyCount,
    /// Whether the theme worker (an import, a create) works in the library; set by the service. While it does, no leftover
    /// staging folder is cleared: it may be the staging folder of that job (WR-02).
    library_busy: Mutex<Option<Arc<dyn Fn() -> bool + Send + Sync>>>,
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
                    searches: VecDeque::new(),
                    report: None,
                    reporting: false,
                    installs: VecDeque::new(),
                    installing: Vec::new(),
                    params: StoreParams {
                        hours: 3,
                        user_agent: String::new(),
                        telemetry: false,
                        consent_answered: false,
                        identity: String::new(),
                    },
                }),
                wake: Condvar::new(),
                busy: BusyCount::default(),
                library_busy: Mutex::new(None),
            }),
            make,
            report,
            idle,
        }
    }

    /// Tells the worker how to ask whether another worker (the theme worker) is writing staging folders into the library.
    pub fn set_library_busy(&self, probe: Arc<dyn Fn() -> bool + Send + Sync>) {
        *self.shared.library_busy.lock().unwrap_or_else(PoisonError::into_inner) = Some(probe);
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
            (self.report)(
                PortalEvent::StoreIndex(StoreIndexView {
                    stage: StoreStageView::Unknown,
                    source: None,
                }),
                None,
            );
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
            (self.report)(PortalEvent::StoreCard { card, ready: false }, None);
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
            Some(card) => (self.report)(PortalEvent::StorePreview { card, ready: false }, None),
        }
    }

    /// Queues the install of one card into `library`. A card that is queued or being installed is not queued twice (a second
    /// click is ignored); at most [`MAX_INSTALLS`] run at once and the rest wait in order. When [`MAX_WAITING_INSTALLS`] wait
    /// already, the request ends Failed and is logged.
    pub fn install(&self, card: StoreCardRef, library: PathBuf, params: StoreParams) {
        let refused = {
            let mut state = lock(&self.shared);
            if state.stopping {
                return;
            }
            if state.installing.contains(&card) || state.installs.iter().any(|request| request.card == card) {
                tracing::debug!(category = %card.category, key = %card.key, "a store install of this card is already queued");
                return;
            }
            if state.installs.len() >= MAX_WAITING_INSTALLS {
                tracing::info!(reason = "queue full", "store install failed");
                drop(state);
                (self.report)(
                    PortalEvent::StoreInstall {
                        card,
                        stage: StoreInstallView::Failed(StoreInstallFailure::Download),
                    },
                    None,
                );
                return;
            }
            state.params = params.clone();
            state.installs.push_back(InstallRequest {
                card: card.clone(),
                library,
                params,
            });
            if self.ensure_running(&mut state) {
                None
            } else {
                state.installs.pop_back();
                Some(card)
            }
        };
        match refused {
            None => self.shared.wake.notify_all(),
            Some(card) => (self.report)(
                PortalEvent::StoreInstall {
                    card,
                    stage: StoreInstallView::Failed(StoreInstallFailure::Download),
                },
                None,
            ),
        }
    }

    /// Queues the Search post of one settled search (SVC-06, D-32, D-44). Only a search of the store page is posted: a Library
    /// search stays local (`search post skipped page=Library`). With the consent unanswered (`search post skipped
    /// consent=unanswered`) or `params.telemetry` off (`search post skipped telemetry=off`) nothing is built, queued or sent and
    /// the worker is not started. A text the server would refuse (blank, over 50 characters) is not queued either. The log
    /// says the page and the length of the text, never the text.
    pub fn search(&self, page: SearchPageView, query: &str, params: StoreParams) {
        if page == SearchPageView::Library {
            tracing::info!(page = "Library", "search post skipped");
            return;
        }
        if !params.consent_answered {
            tracing::info!(consent = "unanswered", "search post skipped");
            return;
        }
        if !params.telemetry {
            tracing::info!(telemetry = "off", "search post skipped");
            return;
        }
        let payload = search_payload(page, query);
        if let Err(reason) = payload.validate() {
            tracing::info!(reason, page = %payload.active_page, length = payload.query_text.chars().count(), "search post not sent");
            return;
        }
        let refused = {
            let mut state = lock(&self.shared);
            if state.stopping {
                return;
            }
            let identity = params.identity.clone();
            state.params = params;
            if state.searches.len() >= MAX_WAITING_SEARCHES {
                state.searches.pop_front();
                tracing::debug!("a search post was dropped, the queue is full");
            }
            state.searches.push_back(SearchJob { payload, identity });
            if self.ensure_running(&mut state) {
                false
            } else {
                state.searches.clear();
                true
            }
        };
        if !refused {
            self.shared.wake.notify_all();
        }
    }

    /// Queues the report of one store theme (STOR-05): the check, then the post, each step told to the dialog with
    /// [`PortalEvent::Report`]. One report is queued or running at a time: a request while one is refused and logged, and the dialog
    /// that is open keeps following the first. The log says the steps and the status, never the email or the notes.
    pub fn report(
        &self,
        card: StoreCardRef,
        reason: ReportReasonView,
        email: String,
        notes: String,
        params: StoreParams,
    ) {
        let refused = {
            let mut state = lock(&self.shared);
            if state.stopping {
                return;
            }
            if state.reporting {
                tracing::info!(reason = "another report is on its way", "report refused");
                return;
            }
            let identity = params.identity.clone();
            state.params = params;
            state.reporting = true;
            state.report = Some(ReportRequest {
                card,
                reason,
                email,
                notes,
                identity,
            });
            if self.ensure_running(&mut state) {
                false
            } else {
                state.report = None;
                state.reporting = false;
                true
            }
        };
        if refused {
            (self.report)(PortalEvent::Report(ReportStateView::Failed { status: None }), None);
        } else {
            self.shared.wake.notify_all();
        }
    }

    /// The service closes: the worker ends after its current job and takes no new work.
    pub fn stop(&self) {
        lock(&self.shared).stopping = true;
        self.shared.wake.notify_all();
    }

    /// Whether the worker has work: a request waits, a job runs (an install included), or a job's last answer has not been handled
    /// by the service yet. A Clear Store Cache and the other clears answer Busy while it is so (SVC-08). The answer carries the
    /// job's hold to the service's main loop, so a Portal that has the answer is never told Busy for that job, and a clear the loop
    /// takes before the answer (an installed theme's Auto Start not run yet) still is. The idle thread that waits for the next
    /// request does not count.
    pub fn busy(&self) -> bool {
        let state = lock(&self.shared);
        self.shared.busy.any()
            || state.refresh_waiting > 0
            || !state.queue.is_empty()
            || !state.in_flight.is_empty()
            || state.preview.is_some()
            || !state.searches.is_empty()
            || state.report.is_some()
            || !state.installs.is_empty()
            || !state.installing.is_empty()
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
            .spawn(move || run(&shared, &make, &report, idle));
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

/// A job taken from the lists; it comes with its hold ([`next_job`]).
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
    Install {
        request: InstallRequest,
        shown: Option<IndexKind>,
        /// Whether no other install runs, so what interrupted installs left can be cleared first.
        clean: bool,
    },
    Search {
        job: SearchJob,
    },
    Report {
        request: ReportRequest,
        shown: Option<IndexKind>,
    },
}

/// Marks the worker as gone when its thread panics, so the next job starts a new one (the job's hold goes as the stack
/// unwinds). A normal end marks it itself, in the locked step that decides to end (a new worker may already run by the time this
/// thread has dropped its steps).
struct PanicMark<'a>(&'a Shared);

impl Drop for PanicMark<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            lock(self.0).running = false;
        }
    }
}

/// Waits for the next job and takes its hold in the locked step that takes it from its list, so [`StoreWorker::busy`] always sees
/// it in one of the two places; ends (`None`, and marks the worker as gone, in the same locked step) after `idle` without one.
fn next_job(shared: &Shared, idle: Duration) -> Option<(Job, BusyHold)> {
    let mut state = lock(shared);
    let mut deadline = None;
    loop {
        if state.stopping {
            state.running = false;
            return None;
        }
        if state.refresh_waiting > 0 {
            let job = Job::Refresh {
                hours: state.params.hours,
            };
            return Some((job, shared.busy.hold()));
        }
        // An install the person asked for starts at once, on a thread of its own; at most MAX_INSTALLS run, the rest wait.
        if state.installing.len() < MAX_INSTALLS
            && let Some(request) = state.installs.pop_front()
        {
            let clean = state.installing.is_empty();
            state.installing.push(request.card.clone());
            let job = Job::Install {
                request,
                shown: state.shown,
                clean,
            };
            return Some((job, shared.busy.hold()));
        }
        // A report is the person's click: it goes before the hover previews and the cards.
        if let Some(request) = state.report.take() {
            let job = Job::Report {
                request,
                shown: state.shown,
            };
            return Some((job, shared.busy.hold()));
        }
        // A hover waits for a person: its preview goes before the cards of the page.
        if let Some(card) = state.preview.take() {
            let job = Job::Preview {
                card,
                hours: state.params.hours,
                shown: state.shown,
            };
            return Some((job, shared.busy.hold()));
        }
        if let Some(job) = state.searches.pop_front() {
            return Some((Job::Search { job }, shared.busy.hold()));
        }
        if !state.queue.is_empty() {
            let count = state.queue.len().min(CARD_PARALLEL);
            let cards: Vec<StoreCardRef> = state.queue.drain(..count).collect();
            state.in_flight.extend(cards.iter().cloned());
            let job = Job::Cards {
                cards,
                hours: state.params.hours,
                shown: state.shown,
            };
            return Some((job, shared.busy.hold()));
        }
        if !state.installing.is_empty() {
            // The worker is not idle while an install runs; its end wakes this loop and the idle time starts then.
            deadline = None;
            state = shared
                .wake
                .wait_timeout(state, Duration::from_millis(500))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
            continue;
        }
        let limit = *deadline.get_or_insert_with(|| Instant::now() + idle);
        let now = Instant::now();
        if now >= limit {
            state.running = false;
            return None;
        }
        state = shared
            .wake
            .wait_timeout(state, limit - now)
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
}

/// The worker thread. Each job sends its last answer with the job's hold, after everything the job changes in the worker's state:
/// the service drops the hold once it has handled that answer, so the job is busy until then and not a moment longer (SVC-08).
/// The answers before the last one come with no hold; a search post has no answer, its hold ends with it.
fn run(shared: &Arc<Shared>, make_arc: &Arc<Make>, report_arc: &Arc<Report>, idle: Duration) {
    let make: &Make = &**make_arc;
    let report: &Report = &**report_arc;
    let progress = |event: PortalEvent| report(event, None);
    let _panic_mark = PanicMark(shared);
    tracing::info!("store worker started");
    let user_agent = lock(shared).params.user_agent.clone();
    let fetch = make(&user_agent);
    // The one parsed index; parsed on the first card job after a refresh and dropped with the worker.
    let mut index: Option<StoreIndex> = None;
    while let Some((job, hold)) = next_job(shared, idle) {
        match job {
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
                // One answer for each request the fetch answers; the last one carries the hold.
                for _ in 1..answers.max(1) {
                    progress(PortalEvent::StoreIndex(view));
                }
                report(PortalEvent::StoreIndex(view), Some(hold));
            }
            Job::Install { request, shown, clean } => {
                // Only while no other install runs: a running install's staging folders are named like leftovers.
                // A staging folder of an import or a create that runs is named like a leftover too (WR-02): with the theme worker
                // busy nothing is cleared, the next install that finds it idle does it.
                let library_busy = shared
                    .library_busy
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_ref()
                    .is_some_and(|probe| probe());
                if clean && library_busy {
                    tracing::debug!("leftover store folders are not cleared, the theme worker uses the library");
                }
                if clean && !library_busy {
                    let removed = clean_leftovers(&request.library, fetch.temporary_dir().as_deref(), &|path| {
                        fetch.recycle(path)
                    });
                    if removed > 0 {
                        tracing::info!(removed, "folders of interrupted store installs were cleared");
                    }
                }
                start_install(shared, make_arc, report_arc, request, shown, hold);
            }
            Job::Search { job } => {
                send_search(&*fetch, &job);
                drop(hold);
            }
            Job::Report { request, shown } => {
                let end = run_report(&*fetch, shown, &request, &progress);
                // The next report is accepted before the dialog hears how this one ended.
                lock(shared).reporting = false;
                report(PortalEvent::Report(end), Some(hold));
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
                report(PortalEvent::StorePreview { card, ready }, Some(hold));
            }
            Job::Cards { cards, hours, shown } => {
                if index.is_none() {
                    index = load_shown(&*fetch, shown);
                }
                let results = fetch_batch(&*fetch, index.as_ref(), &cards, hours);
                lock(shared).in_flight.retain(|card| !cards.contains(card));
                // The last card's answer carries the hold.
                let mut hold = Some(hold);
                let mut answers = cards.into_iter().zip(results).peekable();
                while let Some((card, result)) = answers.next() {
                    tracing::debug!(
                        category = %card.category,
                        key = %card.key,
                        ready = result.ready,
                        fetched = result.fetched,
                        "store card"
                    );
                    let last = answers.peek().is_none();
                    report(
                        PortalEvent::StoreCard {
                            card,
                            ready: result.ready,
                        },
                        if last { hold.take() } else { None },
                    );
                }
            }
        }
    }
    // The client, the parsed index and the queue go with the worker.
    drop(index);
    drop(fetch);
    tracing::info!("store worker stopped");
}

/// Marks the install of its card as finished when its thread drops it (just before the install's last answer, or as the stack
/// unwinds after a panic), and wakes the worker so the next install starts and the idle time begins.
struct InstallMark(Arc<Shared>, StoreCardRef);

impl Drop for InstallMark {
    fn drop(&mut self) {
        lock(&self.0).installing.retain(|card| *card != self.1);
        self.0.wake.notify_all();
    }
}

/// Starts the thread of one install. The thread builds its own steps (its own HTTP client), so the worker's card and preview
/// jobs go on while it runs. The install's `hold` goes with its last answer, from the thread or, when the thread cannot start,
/// from here.
fn start_install(
    shared: &Arc<Shared>,
    make: &Arc<Make>,
    report: &Arc<Report>,
    request: InstallRequest,
    shown: Option<IndexKind>,
    hold: BusyHold,
) {
    let user_agent = lock(shared).params.user_agent.clone();
    let (thread_shared, thread_make, thread_report) = (Arc::clone(shared), Arc::clone(make), Arc::clone(report));
    let card = request.card.clone();
    let mark_card = request.card.clone();
    // Shared with the thread, so a thread that cannot start leaves the hold here for the answer below.
    let hold = Arc::new(Mutex::new(Some(hold)));
    let thread_hold = Arc::clone(&hold);
    let spawned = thread::Builder::new().name("store-install".to_owned()).spawn(move || {
        let mark = InstallMark(Arc::clone(&thread_shared), mark_card);
        let fetch = thread_make(&user_agent);
        let progress = |event: PortalEvent| thread_report(event, None);
        let stage = run_install(&*fetch, shown, &request, &progress);
        // The card leaves the installs that run (a second click on it is taken again, the next install may start) before the
        // Portal hears how this one ended; the hold keeps the worker busy until the service has handled that answer.
        drop(mark);
        let hold = thread_hold.lock().unwrap_or_else(PoisonError::into_inner).take();
        thread_report(
            PortalEvent::StoreInstall {
                card: request.card,
                stage,
            },
            hold,
        );
    });
    if let Err(error) = spawned {
        tracing::warn!(%error, "cannot start the store install thread");
        lock(shared).installing.retain(|running| *running != card);
        let hold = hold.lock().unwrap_or_else(PoisonError::into_inner).take();
        report(
            PortalEvent::StoreInstall {
                card,
                stage: StoreInstallView::Failed(StoreInstallFailure::Download),
            },
            hold,
        );
    }
}

/// How often at most a percent is sent to the Portal.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);

/// Sends a [`StoreInstallView::Downloading`] for a percent that changed, at most four times a second.
fn progress_sender<'a>(card: &'a StoreCardRef, report: &'a dyn Fn(PortalEvent)) -> impl FnMut(u8) + 'a {
    let mut last: Option<(Instant, u8)> = None;
    move |percent| {
        let now = Instant::now();
        let due = last.is_none_or(|(at, sent)| sent != percent && now.duration_since(at) >= PROGRESS_EVERY);
        if due {
            last = Some((now, percent));
            report(PortalEvent::StoreInstall {
                card: card.clone(),
                stage: StoreInstallView::Downloading { percent },
            });
        }
    }
}

/// Runs one install, telling the Portal its percent through `report`; how it ended is returned (the caller sends it as the
/// install's last answer).
fn run_install(
    fetch: &dyn StoreFetch,
    shown: Option<IndexKind>,
    request: &InstallRequest,
    report: &dyn Fn(PortalEvent),
) -> StoreInstallView {
    let card = &request.card;
    let wallpaper = load_shown(fetch, shown).and_then(|index| index.find(&card.category, &card.key).cloned());
    let result = match wallpaper {
        Some(wallpaper) => {
            let mut progress = progress_sender(card, report);
            install_theme(
                fetch,
                &request.library,
                card,
                &wallpaper,
                &request.params,
                &mut progress,
            )
        }
        None => {
            tracing::info!(reason = "not listed", "store install failed");
            Err(StoreInstallFailure::Download)
        }
    };
    match result {
        Ok(folder) => StoreInstallView::Done { folder },
        Err(failure) => StoreInstallView::Failed(failure),
    }
}

const fn failure_text(failure: StoreInstallFailure) -> &'static str {
    match failure {
        StoreInstallFailure::Offline => "offline",
        StoreInstallFailure::Download => "download",
        StoreInstallFailure::Integrity => "integrity",
        StoreInstallFailure::Library => "library",
        StoreInstallFailure::Incompatible => "incompatible",
    }
}

/// What a failed download means for the user: an unreachable network is Offline, another failed request Download, a refused
/// answer Integrity and a file the disk would not take Library.
fn download_failure(error: &InstallError) -> StoreInstallFailure {
    match error {
        _ if error.is_unreachable() => StoreInstallFailure::Offline,
        InstallError::Http(_) => StoreInstallFailure::Download,
        InstallError::Refused(_) => StoreInstallFailure::Integrity,
        InstallError::Io(_) => StoreInstallFailure::Library,
    }
}

/// Whether `name` is exactly an install key: [`KEY_LENGTH`] characters from A-Z, a-z and 0-9.
fn is_install_key(name: &str) -> bool {
    name.len() == KEY_LENGTH && name.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// The folders of `parent` (real folders, not links) whose name `wanted` accepts; a file or a link is never one.
fn folders_named(parent: &Path, wanted: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_type().is_ok_and(|kind| kind.is_dir() && !kind.is_symlink())
                && entry.file_name().to_str().is_some_and(&wanted)
        })
        .map(|entry| entry.path())
        .collect()
}

/// Clears what an interrupted install left behind, before a new install starts while no other runs (STOR-04):
///
/// - the folders of `temporary` (`Cache/Store/Temporary`) named exactly like an install key are deleted;
/// - the folders of `library` named exactly like an install key plus `.tmp` go to the recycle bin through `recycle`.
///
/// Nothing else is touched: not a library folder named like a key without `.tmp` (an installed theme), not a name of another
/// length or with another character, not a file or a link, and not the preview files of `temporary`. Returns how many
/// folders were cleared. It must only be called with the data folder and the library of the running service.
pub fn clean_leftovers(
    library: &Path,
    temporary: Option<&Path>,
    recycle: &dyn Fn(&Path) -> Result<(), String>,
) -> usize {
    let mut cleared = 0;
    if let Some(temporary) = temporary {
        for folder in folders_named(temporary, is_install_key) {
            match fs::remove_dir_all(&folder) {
                Ok(()) => cleared += 1,
                Err(error) => tracing::warn!(%error, "a leftover store download folder could not be removed"),
            }
        }
    }
    let staged = |name: &str| name.strip_suffix(STAGING_SUFFIX).is_some_and(is_install_key);
    for folder in folders_named(library, staged) {
        // A create marks its staging folder; it is never a leftover of the store.
        if folder.join(CREATE_MARKER).exists() {
            continue;
        }
        match recycle(&folder) {
            Ok(()) => cleared += 1,
            Err(reason) => tracing::warn!(%reason, "a leftover store staging folder could not be recycled"),
        }
    }
    cleared
}

/// Removes what an install staged: the download folder `Temporary/<key>` and the library's `<key>.tmp`. Only these two
/// names are touched (the key is new, so nothing else is under them); a preview file of the same Temporary folder is not.
fn remove_staging(download: &Path, staging: &Path) {
    for path in [download, staging] {
        let removed = match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
            Ok(_) => fs::remove_file(path),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        };
        if let Err(error) = removed {
            tracing::warn!(%error, "a store install staging folder could not be removed");
        }
    }
}

/// Installs the theme of `wallpaper` into `library` and returns the folder name it got there (STOR-04, FMT-05):
///
/// 1. a theme whose cached `SucroseInfo.json` says it needs a newer app is refused before any request;
/// 2. a key of 25 letters and digits that no library folder, `<key>.tmp` or download folder uses is picked;
/// 3. with `params.telemetry` on (the answered consent and `General.TelemetryData`, [`privacy::may_send_statistics`]) the Download post
///    is sent with the installation ID, once, before the first listing request; with it off nothing is built or sent. The post's result is logged and never changes the install;
/// 4. the files are downloaded into `Temporary/<key>`, copied into `<library>/<key>.tmp` and checked with the library's own
///    rules (a staged theme that needs a newer app is refused too);
/// 5. `SucroseStore.json` is written last, and the folder is renamed to `<key>`.
///
/// Every failure removes the download folder and the staging folder, so the library never holds a partial theme. Nothing of
/// the theme is run or opened.
pub fn install_theme(
    fetch: &dyn StoreFetch,
    library: &Path,
    card: &StoreCardRef,
    wallpaper: &WallpaperEntry,
    params: &StoreParams,
    progress: &mut dyn FnMut(u8),
) -> Result<String, StoreInstallFailure> {
    let fail = |failure: StoreInstallFailure| {
        tracing::info!(reason = failure_text(failure), "store install failed");
        failure
    };
    let app = app_version();
    let info = fetch.card_info(&card.category, wallpaper);
    if info.as_ref().is_some_and(|info| info.app_version > app) {
        return Err(fail(StoreInstallFailure::Incompatible));
    }
    let Some(temporary) = fetch.temporary_dir() else {
        return Err(fail(StoreInstallFailure::Library));
    };
    for folder in [library, temporary.as_path()] {
        if let Err(error) = fs::create_dir_all(folder) {
            tracing::warn!(%error, "a store install folder could not be created");
            return Err(fail(StoreInstallFailure::Library));
        }
    }
    let key = install_key(|key| {
        library.join(key).exists()
            || library.join(format!("{key}{STAGING_SUFFIX}")).exists()
            || temporary.join(key).exists()
    });
    tracing::info!(key = %key, "store install started");
    if params.telemetry {
        send_download(fetch, wallpaper, info.as_ref(), &params.identity);
    } else if params.consent_answered {
        tracing::info!(telemetry = "off", "download post skipped");
    } else {
        tracing::info!(consent = "unanswered", "download post skipped");
    }
    let download = temporary.join(&key);
    let staging = library.join(format!("{key}{STAGING_SUFFIX}"));
    match stage_theme(fetch, library, &download, &staging, &key, card, wallpaper, progress) {
        Ok(()) => {
            // The staged copy is in the library now; the download folder is only a leftover.
            if let Err(error) = fs::remove_dir_all(&download) {
                tracing::warn!(%error, "the store download folder could not be removed");
            }
            tracing::info!(folder = %key, "store install done");
            Ok(key)
        }
        Err(failure) => {
            remove_staging(&download, &staging);
            Err(fail(failure))
        }
    }
}

/// The payload of the Download post as the legacy store card builds it: this app's version, the store key, the theme's own version
/// and the version of the app it was made with (from the card's cached `SucroseInfo.json`; empty when the card has none, which
/// the server would refuse), and the last segment of the source with the key as the location.
fn download_payload(wallpaper: &WallpaperEntry, info: Option<&SucroseInfo>) -> DownloadTelemetry {
    DownloadTelemetry {
        app_version: app_version().to_string(),
        wallpaper_title: wallpaper.key.clone(),
        wallpaper_version: info.map(|info| info.version.to_string()).unwrap_or_default(),
        wallpaper_location: wallpaper_location(wallpaper),
        wallpaper_app_version: info.map(|info| info.app_version.to_string()).unwrap_or_default(),
    }
}

/// The location the legacy payloads carry: the last segment of the theme's store source, a slash and the key.
fn wallpaper_location(wallpaper: &WallpaperEntry) -> String {
    format!(
        "{}/{}",
        wallpaper.source.rsplit('/').next().unwrap_or_default(),
        wallpaper.key
    )
}

/// The payload of a report as the legacy Theme Reporting dialog builds it: this app's version, the person's email, the store key,
/// the reason's legacy tag, the theme's own version, the location, the notes and the version of the app the theme was made with
/// (the versions come from the card's cached `SucroseInfo.json`; empty when the card has none, which the server would refuse).
fn report_payload(wallpaper: &WallpaperEntry, info: Option<&SucroseInfo>, request: &ReportRequest) -> ReportPayload {
    ReportPayload {
        app_version: app_version().to_string(),
        contact_email: request.email.clone(),
        wallpaper_title: wallpaper.key.clone(),
        related_category: request.reason.tag().to_owned(),
        wallpaper_version: info.map(|info| info.version.to_string()).unwrap_or_default(),
        wallpaper_location: wallpaper_location(wallpaper),
        description_message: request.notes.clone(),
        wallpaper_app_version: info.map(|info| info.app_version.to_string()).unwrap_or_default(),
    }
}

/// Runs one report and tells the dialog the steps before the end: Checking, then (when the server agrees) Sending; the caller sends the
/// returned end state. A report the server would refuse is not sent and does not make the check. The log has the status of each step
/// and never the email, the notes or the identity. Nothing is tried again.
fn run_report(
    fetch: &dyn StoreFetch,
    shown: Option<IndexKind>,
    request: &ReportRequest,
    report: &dyn Fn(PortalEvent),
) -> ReportStateView {
    let say = |state: ReportStateView| report(PortalEvent::Report(state));
    let card = &request.card;
    let wallpaper = load_shown(fetch, shown).and_then(|index| index.find(&card.category, &card.key).cloned());
    let Some(wallpaper) = wallpaper else {
        tracing::info!(reason = "the theme is not in the store index", "report refused");
        return ReportStateView::Failed { status: None };
    };
    let info = fetch.card_info(&card.category, &wallpaper);
    let payload = report_payload(&wallpaper, info.as_ref(), request);
    if let Err(field) = payload.validate() {
        tracing::info!(reason = field, "report refused");
        return ReportStateView::Failed { status: None };
    }
    say(ReportStateView::Checking);
    match fetch.check_report(&request.identity) {
        Ok(status) => tracing::info!(status, "report check"),
        Err(DownloadPostError::NotSent(reason)) => {
            tracing::info!(reason, "report check not made");
            return ReportStateView::CheckFailed;
        }
        Err(DownloadPostError::Http(HttpError::Status(status))) => {
            tracing::info!(status, "report check refused");
            // Legacy `Checking.Status`: any answer of 400 or above is shown as the limit.
            return if status >= 400 {
                ReportStateView::LimitReached
            } else {
                ReportStateView::CheckFailed
            };
        }
        Err(DownloadPostError::Http(error)) => {
            tracing::info!(kind = ?error.kind(), "report check failed");
            return if error.kind() == ErrorKind::Unreachable {
                ReportStateView::Offline
            } else {
                ReportStateView::CheckFailed
            };
        }
    }
    say(ReportStateView::Sending);
    match fetch.post_report(&payload, &request.identity) {
        Ok(status) => {
            tracing::info!(status, "report sent");
            ReportStateView::Sent
        }
        Err(DownloadPostError::NotSent(reason)) => {
            tracing::info!(reason, "report not sent");
            ReportStateView::Failed { status: None }
        }
        Err(DownloadPostError::Http(HttpError::Status(status))) => {
            tracing::info!(status, "report refused");
            ReportStateView::Failed { status: Some(status) }
        }
        Err(DownloadPostError::Http(error)) => {
            tracing::info!(kind = ?error.kind(), "report failed");
            if error.kind() == ErrorKind::Unreachable {
                ReportStateView::Offline
            } else {
                ReportStateView::Failed { status: None }
            }
        }
    }
}

/// Builds and sends the Download post and logs how it went: never the identity, never a path, and the install goes on whatever
/// the result.
fn send_download(fetch: &dyn StoreFetch, wallpaper: &WallpaperEntry, info: Option<&SucroseInfo>, identity: &str) {
    match fetch.post_download(&download_payload(wallpaper, info), identity) {
        Ok(status) => tracing::info!(status, "download post sent"),
        Err(DownloadPostError::NotSent(reason)) => tracing::info!(reason, "download post not sent"),
        Err(DownloadPostError::Http(HttpError::Status(status))) => tracing::info!(status, "download post refused"),
        Err(DownloadPostError::Http(error)) => tracing::info!(kind = ?error.kind(), "download post failed"),
    }
}

/// The payload of the Search post as the legacy search box builds it: the text trimmed, the page name and this app's version.
fn search_payload(page: SearchPageView, query: &str) -> SearchTelemetry {
    SearchTelemetry {
        query_text: query.trim().to_owned(),
        active_page: match page {
            SearchPageView::Library => "Library",
            SearchPageView::Store => "Store",
        }
        .to_owned(),
        app_version: app_version().to_string(),
    }
}

/// Sends the Search post and logs how it went: the page and the length of the text, never the text and never the identity.
/// The post is not tried again whatever the result.
fn send_search(fetch: &dyn StoreFetch, job: &SearchJob) {
    let payload = &job.payload;
    let page = payload.active_page.as_str();
    let length = payload.query_text.chars().count();
    match fetch.post_search(payload, &job.identity) {
        Ok(status) => tracing::info!(status, page, length, "search post sent"),
        Err(SearchPostError::NotSent(reason)) => tracing::info!(reason, page, length, "search post not sent"),
        Err(SearchPostError::Http(HttpError::Status(status))) => tracing::info!(status, "search post refused"),
        Err(SearchPostError::Http(error)) => tracing::info!(kind = ?error.kind(), "search post failed"),
    }
}

/// The steps of an install that leave something behind when they fail: download, copy, check, mark, rename.
#[allow(clippy::too_many_arguments, reason = "the steps share the names one install picked")]
fn stage_theme(
    fetch: &dyn StoreFetch,
    library: &Path,
    download: &Path,
    staging: &Path,
    key: &str,
    card: &StoreCardRef,
    wallpaper: &WallpaperEntry,
    progress: &mut dyn FnMut(u8),
) -> Result<(), StoreInstallFailure> {
    fetch.download(wallpaper, download, progress).map_err(|error| {
        tracing::debug!(%error, "the store theme could not be downloaded");
        download_failure(&error)
    })?;
    copy_tree(download, staging).map_err(|error| {
        tracing::warn!(%error, "the store theme could not be copied into the library");
        StoreInstallFailure::Library
    })?;
    let theme = check_theme(staging, &app_version()).map_err(|reason| {
        tracing::debug!(?reason, "the downloaded store theme is not a usable theme");
        StoreInstallFailure::Integrity
    })?;
    if matches!(theme.compatibility, Compatibility::NeedsNewerApp { .. }) {
        return Err(StoreInstallFailure::Incompatible);
    }
    let marker = StoreMarker {
        category: card.category.clone(),
        key: card.key.clone(),
        source: wallpaper.source.clone(),
        version: theme.info.version.to_string(),
        installed_at: now_iso(),
    };
    write_marker(staging, &marker).map_err(|error| {
        tracing::warn!(%error, file = STORE_MARKER, "the store marker could not be written");
        StoreInstallFailure::Library
    })?;
    fs::rename(staging, library.join(key)).map_err(|error| {
        tracing::warn!(%error, "the staged store theme could not be renamed");
        StoreInstallFailure::Library
    })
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

/// The address of the two telemetry writes of the store (the Download and the Search post): the one base of the telemetry module's
/// writes, so the crash-test build sends them to its closed local address too and nothing reaches a server (T-05-132).
fn telemetry_base() -> &'static str {
    telemetry::writes_base()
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

    fn temporary_dir(&self) -> Option<PathBuf> {
        self.layout.as_ref().map(CacheLayout::temporary_dir)
    }

    fn card_info(&self, category: &str, wallpaper: &WallpaperEntry) -> Option<SucroseInfo> {
        let dir = self.layout.as_ref()?.card_dir(category, &wallpaper.key)?;
        read_info(&dir).ok()
    }

    fn recycle(&self, path: &Path) -> Result<(), String> {
        sucrose_platform::move_to_trash(path).map_err(|error| error.to_string())
    }

    fn download(
        &self,
        wallpaper: &WallpaperEntry,
        dest: &Path,
        progress: &mut dyn FnMut(u8),
    ) -> Result<u64, InstallError> {
        download_theme(
            &self.client,
            SOFERITY,
            &wallpaper.source,
            &wallpaper.key,
            dest,
            wallpaper.size,
            progress,
        )
    }

    fn post_download(&self, payload: &DownloadTelemetry, identity: &str) -> Result<u16, DownloadPostError> {
        soferity::post_download(&self.client, telemetry_base(), identity, payload)
    }

    fn post_search(&self, payload: &SearchTelemetry, identity: &str) -> Result<u16, SearchPostError> {
        soferity::post_search(&self.client, telemetry_base(), identity, payload)
    }

    fn check_report(&self, identity: &str) -> Result<u16, ReportPostError> {
        soferity::check_report(&self.client, SOFERITY, identity)
    }

    fn post_report(&self, payload: &ReportPayload, identity: &str) -> Result<u16, ReportPostError> {
        soferity::post_report(&self.client, SOFERITY, identity, payload)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeSet,
        sync::{
            atomic::{AtomicBool, AtomicU32, Ordering},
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
        /// The download folder of the installs a test runs.
        install_temp: Mutex<Option<PathBuf>>,
        /// What a download does; none writes nothing and succeeds.
        download: Mutex<Option<Arc<DownloadFn>>>,
        downloads: AtomicU32,
        downloads_active: AtomicU32,
        downloads_max: AtomicU32,
        /// The store keys of the Download posts the fake was asked to send.
        posts: Mutex<Vec<String>>,
        /// The folders the fake recycle bin was given.
        recycled: Mutex<Vec<PathBuf>>,
        /// The Search posts the fake was asked to send.
        searches: Mutex<Vec<SearchTelemetry>>,
        /// The identity each of those Search posts was given.
        search_identities: Mutex<Vec<String>>,
        /// The identity of every report check and report post, in order.
        report_identities: Mutex<Vec<String>>,
        /// The card info the fake serves (none unless a test sets it).
        info: Mutex<Option<SucroseInfo>>,
        /// How many report checks were made and the reports the fake was asked to send.
        report_checks: AtomicU32,
        reports: Mutex<Vec<ReportPayload>>,
        /// What the check and the post answer; none answers 200.
        report_check: Mutex<Option<Result<u16, ReportPostError>>>,
        report_post: Mutex<Option<Result<u16, ReportPostError>>>,
        /// A check that waits: it says it started and blocks until the test lets it go.
        report_gate: Mutex<Option<Arc<Gate>>>,
    }

    type DownloadFn = dyn Fn(&Path, &mut dyn FnMut(u8)) -> Result<u64, InstallError> + Send + Sync;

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

        fn temporary_dir(&self) -> Option<PathBuf> {
            self.counters.install_temp.lock().expect("temp").clone()
        }

        fn card_info(&self, _category: &str, _wallpaper: &WallpaperEntry) -> Option<SucroseInfo> {
            self.counters.info.lock().expect("info").clone()
        }

        fn recycle(&self, path: &Path) -> Result<(), String> {
            self.counters
                .recycled
                .lock()
                .expect("recycled")
                .push(path.to_path_buf());
            fs::remove_dir_all(path).map_err(|error| error.to_string())
        }

        fn download(
            &self,
            _wallpaper: &WallpaperEntry,
            dest: &Path,
            progress: &mut dyn FnMut(u8),
        ) -> Result<u64, InstallError> {
            let counters = &self.counters;
            counters.downloads.fetch_add(1, Ordering::SeqCst);
            let active = counters.downloads_active.fetch_add(1, Ordering::SeqCst) + 1;
            counters.downloads_max.fetch_max(active, Ordering::SeqCst);
            let behavior = counters.download.lock().expect("download").clone();
            let result = behavior.map_or(Ok(0), |behavior| behavior(dest, progress));
            counters.downloads_active.fetch_sub(1, Ordering::SeqCst);
            result
        }

        fn post_download(&self, payload: &DownloadTelemetry, _identity: &str) -> Result<u16, DownloadPostError> {
            self.counters
                .posts
                .lock()
                .expect("posts")
                .push(payload.wallpaper_title.clone());
            Ok(200)
        }

        fn post_search(&self, payload: &SearchTelemetry, identity: &str) -> Result<u16, SearchPostError> {
            self.counters
                .search_identities
                .lock()
                .expect("identities")
                .push(identity.to_owned());
            self.counters.searches.lock().expect("searches").push(payload.clone());
            Ok(200)
        }

        fn check_report(&self, identity: &str) -> Result<u16, ReportPostError> {
            self.counters
                .report_identities
                .lock()
                .expect("identities")
                .push(identity.to_owned());
            self.counters.report_checks.fetch_add(1, Ordering::SeqCst);
            let gate = self.counters.report_gate.lock().expect("gate").clone();
            if let Some(gate) = gate {
                gate.started
                    .lock()
                    .expect("started")
                    .send(())
                    .expect("the test listens");
                gate.release
                    .lock()
                    .expect("release")
                    .recv_timeout(Duration::from_secs(10))
                    .expect("the test lets the check go");
            }
            let answer = self.counters.report_check.lock().expect("check").clone();
            answer.unwrap_or(Ok(200))
        }

        fn post_report(&self, payload: &ReportPayload, identity: &str) -> Result<u16, ReportPostError> {
            self.counters
                .report_identities
                .lock()
                .expect("identities")
                .push(identity.to_owned());
            self.counters.reports.lock().expect("reports").push(payload.clone());
            let answer = self.counters.report_post.lock().expect("post").clone();
            answer.unwrap_or(Ok(200))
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
            telemetry: false,
            consent_answered: true,
            identity: TEST_ID.to_owned(),
        }
    }

    /// The installation ID the tests give their requests; a made-up value.
    const TEST_ID: &str = "4f2a9c1e-7b3d-4a68-8e15-0c9d2b7a6f31";

    fn params_with_telemetry() -> StoreParams {
        StoreParams {
            telemetry: true,
            ..params()
        }
    }

    /// The consent question not answered yet: whatever the switch says, nothing is sent (D-42).
    fn params_unanswered() -> StoreParams {
        StoreParams {
            telemetry: false,
            consent_answered: false,
            ..params()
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
        let report: Arc<Report> = Arc::new(move |event, _| seen.lock().expect("events").push(event));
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

    // ---- installs (STOR-04) ----

    use std::sync::atomic::AtomicUsize;

    use sucrose_core::{
        library::check_theme,
        store_marker::{MarkerState, read_marker},
        theme::parse_info,
    };

    /// A scratch folder of its own (per process and per test), removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "sucrose-store-ops-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("the scratch folder can be created");
            Self(dir)
        }

        fn library(&self) -> PathBuf {
            self.0.join("Library")
        }

        fn temporary(&self) -> PathBuf {
            self.0.join("Cache").join("Store").join("Temporary")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The names under a folder, sorted.
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .map(|entries| {
                entries
                    .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    /// A theme a store would serve, written into `dest`.
    fn write_theme(dest: &Path, app_version: &str) {
        fs::create_dir_all(dest).expect("the theme folder");
        let info = format!(
            r#"{{"AppVersion":"{app_version}","Version":"2.1.0.0","Title":"T","Thumbnail":"th.jpg","Preview":"pv.gif","Type":3,"Source":"v.mp4"}}"#
        );
        fs::write(dest.join("SucroseInfo.json"), info).expect("info");
        for name in ["th.jpg", "pv.gif", "v.mp4"] {
            fs::write(dest.join(name), b"x").expect("file");
        }
    }

    fn card() -> StoreCardRef {
        StoreCardRef {
            category: "C".to_owned(),
            key: "k0".to_owned(),
        }
    }

    /// Only the install steps do something; the rest answers as an empty store would.
    struct Stub {
        temp: PathBuf,
        info: Option<SucroseInfo>,
        download: Box<DownloadFn>,
        calls: AtomicU32,
        /// What the steps did, in order: `post` and `download`.
        steps: Mutex<Vec<&'static str>>,
        /// The Download posts the stub was asked to send.
        posts: Mutex<Vec<DownloadTelemetry>>,
        /// The identity each of those posts was given.
        post_identities: Mutex<Vec<String>>,
        /// What the stub answers to a post.
        post_answer: Result<u16, DownloadPostError>,
    }

    impl Stub {
        fn new(
            scratch: &Scratch,
            download: impl Fn(&Path) -> Result<u64, InstallError> + Send + Sync + 'static,
        ) -> Self {
            Self {
                temp: scratch.temporary(),
                info: None,
                download: Box::new(move |dest, _| download(dest)),
                calls: AtomicU32::new(0),
                steps: Mutex::new(Vec::new()),
                posts: Mutex::new(Vec::new()),
                post_identities: Mutex::new(Vec::new()),
                post_answer: Ok(200),
            }
        }
    }

    impl StoreFetch for Stub {
        fn refresh(&self, _hours: u8) -> IndexOutcome {
            IndexOutcome {
                stage: Stage::Unknown,
                shown: None,
                fetched: false,
            }
        }

        fn load_index(&self, _kind: IndexKind) -> Option<StoreIndex> {
            None
        }

        fn card(&self, _category: &str, _wallpaper: &WallpaperEntry, _hours: u8) -> Result<CardOutcome, Stage> {
            Err(Stage::Unknown)
        }

        fn preview(&self, _category: &str, _wallpaper: &WallpaperEntry, _hours: u8) -> Result<PathBuf, Stage> {
            Err(Stage::Unknown)
        }

        fn temporary_dir(&self) -> Option<PathBuf> {
            Some(self.temp.clone())
        }

        fn card_info(&self, _category: &str, _wallpaper: &WallpaperEntry) -> Option<SucroseInfo> {
            self.info.clone()
        }

        fn recycle(&self, _path: &Path) -> Result<(), String> {
            Ok(())
        }

        fn download(
            &self,
            _wallpaper: &WallpaperEntry,
            dest: &Path,
            progress: &mut dyn FnMut(u8),
        ) -> Result<u64, InstallError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.steps.lock().expect("steps").push("download");
            progress(0);
            (self.download)(dest, progress)
        }

        fn post_download(&self, payload: &DownloadTelemetry, identity: &str) -> Result<u16, DownloadPostError> {
            self.steps.lock().expect("steps").push("post");
            self.post_identities
                .lock()
                .expect("identities")
                .push(identity.to_owned());
            self.posts.lock().expect("posts").push(payload.clone());
            self.post_answer.clone()
        }

        fn post_search(&self, _payload: &SearchTelemetry, _identity: &str) -> Result<u16, SearchPostError> {
            Err(SearchPostError::NotSent("identity"))
        }

        fn check_report(&self, _identity: &str) -> Result<u16, ReportPostError> {
            Err(ReportPostError::NotSent("identity"))
        }

        fn post_report(&self, _payload: &ReportPayload, _identity: &str) -> Result<u16, ReportPostError> {
            Err(ReportPostError::NotSent("identity"))
        }
    }

    fn install_with(stub: &Stub, scratch: &Scratch) -> Result<String, StoreInstallFailure> {
        install_with_telemetry(stub, scratch, false)
    }

    fn install_with_telemetry(stub: &Stub, scratch: &Scratch, telemetry: bool) -> Result<String, StoreInstallFailure> {
        let params = if telemetry { params_with_telemetry() } else { params() };
        install_with_params(stub, scratch, &params)
    }

    fn install_with_params(
        stub: &Stub,
        scratch: &Scratch,
        params: &StoreParams,
    ) -> Result<String, StoreInstallFailure> {
        install_theme(
            stub,
            &scratch.library(),
            &card(),
            &wallpaper("k0".to_owned()),
            params,
            &mut |_| {},
        )
    }

    #[test]
    fn the_download_post_needs_the_answer_and_carries_the_installation_id() {
        // The answer is missing: no post, whatever the switch says.
        let scratch = Scratch::new();
        let stub = Stub::new(&scratch, |dest| {
            write_theme(dest, "26.10.19.0");
            Ok(1)
        });
        let unanswered = StoreParams {
            telemetry: false,
            consent_answered: false,
            ..params()
        };
        assert!(install_with_params(&stub, &scratch, &unanswered).is_ok());
        assert!(
            stub.posts.lock().expect("posts").is_empty(),
            "no Download post before the consent answer"
        );

        // Answered with the switch on: one post, with the ID of the request.
        let scratch = Scratch::new();
        let stub = Stub::new(&scratch, |dest| {
            write_theme(dest, "26.10.19.0");
            Ok(1)
        });
        assert!(install_with_params(&stub, &scratch, &params_with_telemetry()).is_ok());
        assert_eq!(stub.posts.lock().expect("posts").len(), 1);
        assert_eq!(
            stub.post_identities.lock().expect("identities").as_slice(),
            [TEST_ID.to_owned()]
        );
    }

    /// Nothing of the install is left: no staging folder in the library, no download folder.
    fn assert_clean(scratch: &Scratch, library_keeps: &[&str]) {
        let library = names(&scratch.library());
        assert_eq!(library, library_keeps, "the library holds only what it held before");
        assert!(names(&scratch.temporary()).is_empty(), "no download folder is left");
    }

    #[test]
    fn store_ops_install_puts_a_whole_marked_theme_into_the_library() {
        let scratch = Scratch::new();
        fs::create_dir_all(scratch.temporary()).expect("temporary");
        // A preview of the same Temporary folder is not an install folder and stays.
        fs::write(scratch.temporary().join("Preview-C-k0-preview.gif"), b"gif").expect("preview");
        let stub = Stub::new(&scratch, |dest| {
            write_theme(dest, "26.10.19.0");
            fs::create_dir_all(dest.join("sub")).expect("sub");
            fs::write(dest.join("sub").join("a.txt"), b"abc").expect("file");
            Ok(7)
        });
        let mut percents = Vec::new();

        let folder = install_theme(
            &stub,
            &scratch.library(),
            &card(),
            &wallpaper("k0".to_owned()),
            &params(),
            &mut |percent| percents.push(percent),
        )
        .expect("the install works");

        assert_eq!(folder.len(), 25);
        assert!(folder.bytes().all(|byte| byte.is_ascii_alphanumeric()), "{folder}");
        assert_eq!(
            names(&scratch.library()),
            std::slice::from_ref(&folder),
            "only the finished folder, no .tmp"
        );
        let theme = scratch.library().join(&folder);
        check_theme(&theme, &app_version()).expect("the theme is whole");
        assert_eq!(fs::read(theme.join("sub").join("a.txt")).expect("file"), b"abc");
        match read_marker(&theme) {
            MarkerState::Store(marker) => {
                assert_eq!(
                    (marker.category.as_str(), marker.key.as_str(), marker.source.as_str()),
                    ("C", "k0", "src/C")
                );
                assert_eq!(marker.version, "2.1.0.0", "the version of the installed theme");
                assert!(marker.installed_at.ends_with('Z'));
            }
            other => panic!("expected a store marker, got {other:?}"),
        }
        assert_eq!(
            names(&scratch.temporary()),
            ["Preview-C-k0-preview.gif"],
            "only the download folder went"
        );
        assert_eq!(percents.first(), Some(&0));
        // The marker is the last file written: the folder the download made had none.
        assert!(!scratch.temporary().join(&folder).exists());
    }

    #[test]
    fn store_ops_install_two_themes_get_two_keys() {
        let scratch = Scratch::new();
        let stub = Stub::new(&scratch, |dest| {
            write_theme(dest, "26.10.19.0");
            Ok(0)
        });
        let first = install_with(&stub, &scratch).expect("the first install");
        let second = install_with(&stub, &scratch).expect("the second install");
        assert_ne!(first, second);
        assert_eq!(names(&scratch.library()).len(), 2);
    }

    #[test]
    fn store_ops_install_a_listing_that_fails_leaves_nothing() {
        let scratch = Scratch::new();
        for (error, expected) in [
            (
                InstallError::Http(sucrose_http::HttpError::Unreachable("no network".to_owned())),
                StoreInstallFailure::Offline,
            ),
            (
                InstallError::Http(sucrose_http::HttpError::Status(404)),
                StoreInstallFailure::Download,
            ),
            (
                InstallError::Refused("the listing is not valid".to_owned()),
                StoreInstallFailure::Integrity,
            ),
        ] {
            let error = Mutex::new(Some(error));
            let stub = Stub::new(&scratch, move |_| {
                Err(error.lock().expect("error").take().expect("one use"))
            });
            assert_eq!(install_with(&stub, &scratch), Err(expected));
            assert_clean(&scratch, &[]);
        }
    }

    #[test]
    fn store_ops_install_a_download_that_breaks_midway_leaves_nothing() {
        let scratch = Scratch::new();
        let stub = Stub::new(&scratch, |dest| {
            write_theme(dest, "26.10.19.0");
            fs::write(dest.join("big.bin"), b"half").expect("partial file");
            Err(InstallError::Http(sucrose_http::HttpError::Io(
                "the connection broke".to_owned(),
            )))
        });
        assert_eq!(install_with(&stub, &scratch), Err(StoreInstallFailure::Download));
        assert_clean(&scratch, &[]);
    }

    #[test]
    fn store_ops_install_a_file_of_another_size_than_listed_leaves_nothing() {
        let scratch = Scratch::new();
        let stub = Stub::new(&scratch, |dest| {
            write_theme(dest, "26.10.19.0");
            Err(InstallError::Refused(
                "a file has 4 bytes and the listing gives 5".to_owned(),
            ))
        });
        assert_eq!(install_with(&stub, &scratch), Err(StoreInstallFailure::Integrity));
        assert_clean(&scratch, &[]);
    }

    #[test]
    fn store_ops_install_a_theme_that_fails_the_check_leaves_nothing() {
        let scratch = Scratch::new();
        let stub = Stub::new(&scratch, |dest| {
            write_theme(dest, "26.10.19.0");
            fs::remove_file(dest.join("pv.gif")).expect("remove the preview");
            Ok(1)
        });
        assert_eq!(install_with(&stub, &scratch), Err(StoreInstallFailure::Integrity));
        assert_clean(&scratch, &[]);
        // No marker was written: the marker comes after the check.
    }

    #[test]
    fn store_ops_install_a_copy_that_fails_leaves_nothing() {
        let scratch = Scratch::new();
        let library = scratch.library();
        let stub = Stub::new(&scratch, {
            let library = library.clone();
            move |dest| {
                write_theme(dest, "26.10.19.0");
                // A file where the staging folder goes: the copy cannot create it.
                let key = dest.file_name().expect("the key").to_string_lossy().into_owned();
                fs::write(library.join(format!("{key}.tmp")), b"in the way").expect("obstacle");
                Ok(1)
            }
        });
        assert_eq!(install_with(&stub, &scratch), Err(StoreInstallFailure::Library));
        assert_clean(&scratch, &[]);
    }

    #[test]
    fn store_ops_install_a_marker_that_cannot_be_written_leaves_nothing() {
        let scratch = Scratch::new();
        let stub = Stub::new(&scratch, |dest| {
            write_theme(dest, "26.10.19.0");
            // A folder where the marker goes: the rename of the marker fails.
            fs::create_dir_all(dest.join(STORE_MARKER)).expect("obstacle");
            Ok(1)
        });
        assert_eq!(install_with(&stub, &scratch), Err(StoreInstallFailure::Library));
        assert_clean(&scratch, &[]);
    }

    #[test]
    fn store_ops_install_a_rename_that_fails_leaves_nothing_of_its_own() {
        let scratch = Scratch::new();
        let library = scratch.library();
        let obstacle: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let stub = Stub::new(&scratch, {
            let (library, obstacle) = (library.clone(), Arc::clone(&obstacle));
            move |dest| {
                write_theme(dest, "26.10.19.0");
                // A folder that is not empty where the finished theme goes: the rename fails.
                let key = dest.file_name().expect("the key").to_string_lossy().into_owned();
                fs::create_dir_all(library.join(&key)).expect("obstacle");
                fs::write(library.join(&key).join("x"), b"x").expect("obstacle file");
                *obstacle.lock().expect("obstacle") = Some(key);
                Ok(1)
            }
        });
        assert_eq!(install_with(&stub, &scratch), Err(StoreInstallFailure::Library));
        let key = obstacle.lock().expect("obstacle").clone().expect("the install ran");
        assert_eq!(
            names(&library),
            std::slice::from_ref(&key),
            "no .tmp folder; what the test put there is not touched"
        );
        assert!(library.join(&key).join("x").is_file());
        assert!(names(&scratch.temporary()).is_empty());
    }

    fn theme_info() -> SucroseInfo {
        parse_info(
            r#"{"AppVersion":"2.4.0.0","Version":"3.1.0.0","Title":"T","Thumbnail":"th.jpg","Preview":"pv.gif","Type":3,"Source":"v.mp4"}"#,
        )
        .expect("an info")
    }

    #[test]
    fn store_ops_install_with_telemetry_off_sends_no_download_post() {
        let scratch = Scratch::new();
        let mut stub = Stub::new(&scratch, |dest| {
            write_theme(dest, "26.10.19.0");
            Ok(1)
        });
        stub.info = Some(theme_info());

        let result = install_with_telemetry(&stub, &scratch, false);

        assert!(result.is_ok(), "{result:?}");
        assert!(
            stub.posts.lock().expect("posts").is_empty(),
            "nothing was built or sent"
        );
        assert_eq!(*stub.steps.lock().expect("steps"), ["download"]);
    }

    #[test]
    fn store_ops_install_with_telemetry_on_posts_once_before_the_listing() {
        let scratch = Scratch::new();
        let mut stub = Stub::new(&scratch, |dest| {
            write_theme(dest, "26.10.19.0");
            Ok(1)
        });
        stub.info = Some(theme_info());

        let result = install_with_telemetry(&stub, &scratch, true);

        assert!(result.is_ok(), "{result:?}");
        assert_eq!(
            *stub.steps.lock().expect("steps"),
            ["post", "download"],
            "one post, and it goes before the download starts (the listing is its first request)"
        );
        let posts = stub.posts.lock().expect("posts");
        assert_eq!(
            posts[0],
            DownloadTelemetry {
                app_version: app_version().to_string(),
                wallpaper_title: "k0".to_owned(),
                wallpaper_version: "3.1.0.0".to_owned(),
                wallpaper_location: "C/k0".to_owned(),
                wallpaper_app_version: "2.4.0.0".to_owned(),
            },
            "the legacy payload: the key, the last segment of the source and the key, the card's versions"
        );
        assert_eq!(posts[0].validate(), Ok(()), "the server accepts it");
    }

    #[test]
    fn store_ops_a_post_that_fails_does_not_stop_the_install() {
        let answers = [
            Err(DownloadPostError::NotSent("identity")),
            Err(DownloadPostError::Http(HttpError::Status(422))),
            Err(DownloadPostError::Http(HttpError::Unreachable("down".to_owned()))),
            Ok(200),
        ];
        for answer in answers {
            let scratch = Scratch::new();
            let mut stub = Stub::new(&scratch, |dest| {
                write_theme(dest, "26.10.19.0");
                Ok(1)
            });
            stub.post_answer = answer.clone();

            let result = install_with_telemetry(&stub, &scratch, true);

            assert!(result.is_ok(), "{answer:?}: {result:?}");
            assert_eq!(stub.calls.load(Ordering::SeqCst), 1, "{answer:?}: the download went on");
        }
    }

    #[test]
    fn store_ops_a_theme_for_a_newer_app_sends_no_download_post() {
        let scratch = Scratch::new();
        let mut stub = Stub::new(&scratch, |dest| {
            write_theme(dest, "26.10.19.0");
            Ok(1)
        });
        stub.info = Some(
            parse_info(r#"{"AppVersion":"99.1.1.0","Title":"T","Thumbnail":"th.jpg","Preview":"pv.gif","Type":3,"Source":"v.mp4"}"#)
                .expect("an info"),
        );

        assert_eq!(
            install_with_telemetry(&stub, &scratch, true),
            Err(StoreInstallFailure::Incompatible)
        );
        assert!(
            stub.posts.lock().expect("posts").is_empty(),
            "no install, no download to report"
        );
    }

    #[test]
    fn store_ops_the_location_is_the_last_segment_of_the_source_and_the_key() {
        let mut entry = wallpaper("k9".to_owned());
        for (source, location) in [
            ("src/C", "C/k9"),
            ("a/b/Wallpaper", "Wallpaper/k9"),
            ("Plain", "Plain/k9"),
        ] {
            source.clone_into(&mut entry.source);
            assert_eq!(download_payload(&entry, None).wallpaper_location, location);
        }
        let payload = download_payload(&entry, None);
        assert_eq!(
            payload.wallpaper_version, "",
            "a card without cached details has no version to report"
        );
        assert_eq!(
            payload.validate(),
            Err("WallpaperVersion"),
            "so the server's rules refuse it and it is not sent"
        );
    }

    #[test]
    fn store_ops_three_installs_send_three_posts_one_each() {
        let scratch = Scratch::new();
        let rig = rig(Duration::from_secs(30), None, 3);
        set_download(&rig, &scratch, |dest, _| {
            write_theme(dest, "26.10.19.0");
            Ok(1)
        });

        for number in 0..3 {
            rig.worker
                .install(card_of(number), scratch.library(), params_with_telemetry());
        }
        // A second click on a card that is queued or installing is ignored and sends nothing.
        rig.worker
            .install(card_of(0), scratch.library(), params_with_telemetry());

        wait_until("the installs to end", || finished(&rig).len() == 3);
        let mut posts = rig.counters.posts.lock().expect("posts").clone();
        posts.sort();
        assert_eq!(posts, ["k0", "k1", "k2"], "one post per card");
        rig.worker.stop();
    }

    #[test]
    fn store_ops_an_install_with_telemetry_off_through_the_worker_posts_nothing() {
        let scratch = Scratch::new();
        let rig = rig(Duration::from_secs(30), None, 1);
        set_download(&rig, &scratch, |dest, _| {
            write_theme(dest, "26.10.19.0");
            Ok(1)
        });

        rig.worker.install(card_of(0), scratch.library(), params());

        wait_until("the install to end", || !finished(&rig).is_empty());
        assert!(rig.counters.posts.lock().expect("posts").is_empty());
        rig.worker.stop();
    }

    #[test]
    fn store_ops_search_with_telemetry_off_sends_nothing() {
        let rig = rig(Duration::from_secs(30), None, 0);

        rig.worker.search(SearchPageView::Store, "rain", params());
        rig.worker.search(SearchPageView::Library, "rain", params());

        assert_eq!(
            rig.counters.makes.load(Ordering::SeqCst),
            0,
            "with the setting off nothing is queued and the worker is not even started"
        );
        assert!(rig.counters.searches.lock().expect("searches").is_empty());
        rig.worker.stop();
    }

    #[test]
    fn store_ops_search_with_telemetry_on_posts_once() {
        let rig = rig(Duration::from_secs(30), None, 0);

        rig.worker
            .search(SearchPageView::Store, "  rain ", params_with_telemetry());
        wait_until("the first post", || {
            rig.counters.searches.lock().expect("searches").len() == 1
        });
        // What the server would refuse is not queued: a blank text and one over fifty characters.
        rig.worker.search(SearchPageView::Store, "   ", params_with_telemetry());
        rig.worker
            .search(SearchPageView::Store, &"x".repeat(51), params_with_telemetry());
        // A Library search is never posted (D-44).
        rig.worker
            .search(SearchPageView::Library, "rain", params_with_telemetry());
        // The same text again (typed again after clearing the box) is a new search: it posts again.
        rig.worker
            .search(SearchPageView::Store, "rain", params_with_telemetry());
        wait_until("the second post", || {
            rig.counters.searches.lock().expect("searches").len() == 2
        });

        let posts = rig.counters.searches.lock().expect("searches").clone();
        assert_eq!(
            posts[0].query_text, "rain",
            "the text is trimmed and otherwise as typed"
        );
        assert_eq!(posts[0].active_page, "Store");
        assert_eq!(posts[0].app_version, app_version().to_string());
        assert_eq!(posts[1].query_text, "rain");
        assert_eq!(posts[1].active_page, "Store");
        assert!(posts.iter().all(|post| post.validate().is_ok()));
        assert_eq!(rig.counters.makes.load(Ordering::SeqCst), 1, "one worker sent them all");
        rig.worker.stop();
    }

    #[test]
    fn a_store_search_before_the_consent_answer_sends_nothing() {
        let rig = rig(Duration::from_secs(30), None, 0);

        // Both switches on in the settings, but the answer is missing: the gate says no.
        let mut settings = Settings::default();
        settings.general.telemetry_data = true;
        settings.general.exception_data = true;
        settings.general.installation_id = TEST_ID.to_owned();
        rig.worker
            .search(SearchPageView::Store, "rain", StoreParams::from_settings(&settings));
        rig.worker.search(SearchPageView::Store, "rain", params_unanswered());

        assert_eq!(
            rig.counters.makes.load(Ordering::SeqCst),
            0,
            "nothing is queued and the worker is not even started"
        );
        assert!(rig.counters.searches.lock().expect("searches").is_empty());
        rig.worker.stop();
    }

    #[test]
    fn an_answered_store_search_is_sent_with_the_installation_id() {
        let rig = rig(Duration::from_secs(30), None, 0);

        let mut settings = Settings::default();
        settings.general.consent_answered = true;
        settings.general.telemetry_data = true;
        settings.general.installation_id = TEST_ID.to_owned();
        rig.worker
            .search(SearchPageView::Store, "rain", StoreParams::from_settings(&settings));
        wait_until("the post", || {
            rig.counters.searches.lock().expect("searches").len() == 1
        });

        assert_eq!(
            rig.counters.search_identities.lock().expect("identities").as_slice(),
            [TEST_ID.to_owned()],
            "the post carries the ID of the request"
        );
        rig.worker.stop();
    }

    #[test]
    fn a_library_search_is_never_posted() {
        let rig = rig(Duration::from_secs(30), None, 0);

        rig.worker
            .search(SearchPageView::Library, "rain", params_with_telemetry());

        assert_eq!(
            rig.counters.makes.load(Ordering::SeqCst),
            0,
            "a Library search starts no worker"
        );
        assert!(rig.counters.searches.lock().expect("searches").is_empty());
        rig.worker.stop();
    }

    #[test]
    fn store_ops_searches_wait_in_a_bounded_queue() {
        let (started, release) = mpsc::channel();
        let (let_go, held) = mpsc::channel();
        let gate = Arc::new(Gate {
            started: Mutex::new(started),
            release: Mutex::new(held),
        });
        let rig = rig(Duration::from_secs(30), Some(gate), 0);
        // A refresh holds the worker, so the searches queue up behind it.
        rig.worker.refresh(params());
        release
            .recv_timeout(Duration::from_secs(10))
            .expect("the refresh started");

        for number in 0..MAX_WAITING_SEARCHES + 3 {
            rig.worker
                .search(SearchPageView::Store, &format!("q{number}"), params_with_telemetry());
        }
        let_go.send(()).expect("let the refresh go");

        wait_until("the queued posts", || {
            rig.counters.searches.lock().expect("searches").len() == MAX_WAITING_SEARCHES
        });
        let texts: Vec<String> = rig
            .counters
            .searches
            .lock()
            .expect("searches")
            .iter()
            .map(|post| post.query_text.clone())
            .collect();
        assert_eq!(
            texts.first().map(String::as_str),
            Some("q3"),
            "the oldest were dropped: {texts:?}"
        );
        rig.worker.stop();
    }

    /// What the check answers, what the post answers (none answers 200), and the states the dialog is told.
    type ReportCase = (
        Option<Result<u16, ReportPostError>>,
        Option<Result<u16, ReportPostError>>,
        Vec<ReportStateView>,
    );

    fn report_request(rig: &Rig, reason: ReportReasonView, notes: &str) {
        report_request_with(rig, reason, notes, params());
    }

    fn report_request_with(rig: &Rig, reason: ReportReasonView, notes: &str, params: StoreParams) {
        rig.worker.report(
            card(),
            reason,
            "someone@example.com".to_owned(),
            notes.to_owned(),
            params,
        );
    }

    #[test]
    fn a_report_is_sent_with_the_installation_id_whatever_the_answer() {
        let rig = rig(Duration::from_secs(30), None, 1);
        *rig.counters.info.lock().expect("info") = Some(theme_info());

        // The consent is unanswered: a report is the person's own click, so it still goes, with the ID.
        report_request_with(&rig, ReportReasonView::Spam, "Spam.", params_unanswered());
        let states = wait_for_report_states(&rig, 3);

        assert_eq!(states.last(), Some(&ReportStateView::Sent));
        assert_eq!(
            rig.counters.report_identities.lock().expect("identities").as_slice(),
            [TEST_ID.to_owned(), TEST_ID.to_owned()],
            "the check and the post carry the ID"
        );
        rig.worker.stop();
    }

    /// The report states the Portal was told so far, in order.
    fn report_states(rig: &Rig) -> Vec<ReportStateView> {
        rig.events
            .lock()
            .expect("events")
            .iter()
            .filter_map(|event| match event {
                PortalEvent::Report(state) => Some(*state),
                _ => None,
            })
            .collect()
    }

    /// Waits until the Portal was told `count` report states in all.
    fn wait_for_report_states(rig: &Rig, count: usize) -> Vec<ReportStateView> {
        wait_until("the report states", || report_states(rig).len() >= count);
        report_states(rig)
    }

    #[test]
    fn store_ops_report_states_follow_the_check_and_the_post() {
        use ReportStateView::{CheckFailed, Checking, Failed, LimitReached, Offline, Sending, Sent};

        let rig = rig(Duration::from_secs(30), None, 1);
        *rig.counters.info.lock().expect("info") = Some(theme_info());
        let unreachable = || Err(ReportPostError::Http(HttpError::Unreachable("down".to_owned())));
        let status = |status| Err(ReportPostError::Http(HttpError::Status(status)));
        // (what the check answers, what the post answers, the states the dialog is told after the earlier cases)
        let cases: Vec<ReportCase> = vec![
            (None, None, vec![Checking, Sending, Sent]),
            (Some(status(422)), None, vec![Checking, LimitReached]),
            (Some(status(500)), None, vec![Checking, LimitReached]),
            (Some(unreachable()), None, vec![Checking, Offline]),
            (
                Some(Err(ReportPostError::Http(HttpError::Tls("bad".to_owned())))),
                None,
                vec![Checking, CheckFailed],
            ),
            (
                Some(Err(ReportPostError::NotSent("identity"))),
                None,
                vec![Checking, CheckFailed],
            ),
            (
                None,
                Some(status(500)),
                vec![Checking, Sending, Failed { status: Some(500) }],
            ),
            (None, Some(unreachable()), vec![Checking, Sending, Offline]),
            (
                None,
                Some(Err(ReportPostError::Http(HttpError::Io("cut".to_owned())))),
                vec![Checking, Sending, Failed { status: None }],
            ),
        ];

        let mut told = 0;
        for (number, (check, post, expected)) in cases.into_iter().enumerate() {
            *rig.counters.report_check.lock().expect("check") = check;
            *rig.counters.report_post.lock().expect("post") = post;
            report_request(&rig, ReportReasonView::Nudity, "It breaks the rules.");
            let states = wait_for_report_states(&rig, told + expected.len());
            assert_eq!(states[told..], expected[..], "case {number}");
            told = states.len();
        }

        let reports = rig.counters.reports.lock().expect("reports").clone();
        let first = &reports[0];
        assert_eq!(first.related_category, "Nudity", "the reason's legacy tag");
        assert_eq!(first.contact_email, "someone@example.com");
        assert_eq!(first.description_message, "It breaks the rules.");
        assert_eq!(first.wallpaper_title, "k0", "the store key");
        assert_eq!(
            first.wallpaper_location, "C/k0",
            "the last segment of the source, a slash, the key"
        );
        assert_eq!(first.wallpaper_version, "3.1.0.0");
        assert_eq!(first.wallpaper_app_version, "2.4.0.0");
        assert_eq!(first.app_version, app_version().to_string());
        assert!(reports.iter().all(|report| report.validate().is_ok()));
        // A refused check sends no report; the cases that reached the post are the first, the seventh, eighth and ninth.
        assert_eq!(reports.len(), 4);
        assert_eq!(
            rig.counters.report_checks.load(Ordering::SeqCst),
            9,
            "one check per report"
        );
        rig.worker.stop();
    }

    #[test]
    fn store_ops_a_report_the_server_would_refuse_makes_no_request() {
        let rig = rig(Duration::from_secs(30), None, 1);
        // No cached info: the theme's versions are empty, which the server refuses.
        report_request(&rig, ReportReasonView::Other, "Notes.");
        assert_eq!(
            wait_for_report_states(&rig, 1),
            [ReportStateView::Failed { status: None }]
        );
        *rig.counters.info.lock().expect("info") = Some(theme_info());
        // Notes over 2500 characters, and an empty email.
        report_request(&rig, ReportReasonView::Other, &"n".repeat(2501));
        assert_eq!(
            wait_for_report_states(&rig, 2)[1],
            ReportStateView::Failed { status: None }
        );
        rig.worker.report(
            card(),
            ReportReasonView::Other,
            String::new(),
            "Notes.".to_owned(),
            params(),
        );
        assert_eq!(
            wait_for_report_states(&rig, 3)[2],
            ReportStateView::Failed { status: None }
        );
        // A card that is not in the index.
        rig.worker.report(
            StoreCardRef {
                category: "C".to_owned(),
                key: "unknown".to_owned(),
            },
            ReportReasonView::Other,
            "someone@example.com".to_owned(),
            "Notes.".to_owned(),
            params(),
        );
        assert_eq!(
            wait_for_report_states(&rig, 4)[3],
            ReportStateView::Failed { status: None }
        );

        assert_eq!(
            rig.counters.report_checks.load(Ordering::SeqCst),
            0,
            "no check was made"
        );
        assert!(rig.counters.reports.lock().expect("reports").is_empty());
        assert!(
            report_states(&rig)
                .iter()
                .all(|state| *state != ReportStateView::Checking),
            "the dialog was never told it is checking"
        );
        rig.worker.stop();
    }

    #[test]
    fn store_ops_a_second_report_while_one_runs_is_refused() {
        let (started, release) = mpsc::channel();
        let (let_go, held) = mpsc::channel();
        let rig = rig(Duration::from_secs(30), None, 1);
        *rig.counters.info.lock().expect("info") = Some(theme_info());
        *rig.counters.report_gate.lock().expect("gate") = Some(Arc::new(Gate {
            started: Mutex::new(started),
            release: Mutex::new(held),
        }));

        report_request(&rig, ReportReasonView::Spam, "First.");
        release
            .recv_timeout(Duration::from_secs(10))
            .expect("the check of the first report started");
        report_request(&rig, ReportReasonView::Spam, "Second.");
        let_go.send(()).expect("let the check go");

        let states = wait_for_report_states(&rig, 3);
        assert_eq!(
            states,
            [
                ReportStateView::Checking,
                ReportStateView::Sending,
                ReportStateView::Sent
            ]
        );
        let reports = rig.counters.reports.lock().expect("reports").clone();
        assert_eq!(reports.len(), 1, "the second report was refused, not queued");
        assert_eq!(reports[0].description_message, "First.");
        assert_eq!(rig.counters.report_checks.load(Ordering::SeqCst), 1);

        // The next report after the first ended is accepted.
        *rig.counters.report_gate.lock().expect("gate") = None;
        report_request(&rig, ReportReasonView::Spam, "Third.");
        wait_for_report_states(&rig, 6);
        assert_eq!(rig.counters.reports.lock().expect("reports").len(), 2);
        rig.worker.stop();
    }

    #[test]
    fn store_ops_a_theme_for_a_newer_app_is_refused_before_any_download() {
        let scratch = Scratch::new();
        let mut stub = Stub::new(&scratch, |dest| {
            write_theme(dest, "26.10.19.0");
            Ok(1)
        });
        stub.info = Some(
            parse_info(r#"{"AppVersion":"99.1.1.0","Title":"T","Thumbnail":"th.jpg","Preview":"pv.gif","Type":3,"Source":"v.mp4"}"#)
                .expect("an info"),
        );
        assert_eq!(install_with(&stub, &scratch), Err(StoreInstallFailure::Incompatible));
        assert_eq!(stub.calls.load(Ordering::SeqCst), 0, "no request was made");
        assert!(!scratch.library().exists() || names(&scratch.library()).is_empty());
        assert!(names(&scratch.temporary()).is_empty());
    }

    #[test]
    fn store_ops_install_a_downloaded_theme_for_a_newer_app_is_refused_and_removed() {
        let scratch = Scratch::new();
        let stub = Stub::new(&scratch, |dest| {
            write_theme(dest, "99.1.1.0");
            Ok(1)
        });
        assert_eq!(install_with(&stub, &scratch), Err(StoreInstallFailure::Incompatible));
        assert_clean(&scratch, &[]);
    }

    #[test]
    fn store_ops_install_never_overwrites_a_folder_of_the_library() {
        let scratch = Scratch::new();
        fs::create_dir_all(scratch.library().join("Existing")).expect("an existing theme");
        let stub = Stub::new(&scratch, |dest| {
            write_theme(dest, "26.10.19.0");
            Ok(1)
        });
        let folder = install_with(&stub, &scratch).expect("the install works");
        assert_ne!(folder, "Existing");
        let mut expected = vec!["Existing".to_owned(), folder];
        expected.sort();
        assert_eq!(names(&scratch.library()), expected);
    }

    #[test]
    fn store_ops_install_progress_goes_out_at_most_four_times_a_second() {
        let events = Mutex::new(Vec::new());
        let report = |event: PortalEvent| events.lock().expect("events").push(event);
        let reference = card();
        let mut send = progress_sender(&reference, &report);

        // A burst: ninety-nine changes in no time at all.
        for percent in 0..=99 {
            send(percent);
        }
        let burst = events.lock().expect("events").len();
        assert_eq!(burst, 1, "the first percent goes out, the rest of the burst waits");
        thread::sleep(PROGRESS_EVERY + Duration::from_millis(30));
        send(99);
        send(99);
        let events = events.lock().expect("events");
        assert_eq!(
            events.len(),
            2,
            "one more after the wait, and an unchanged percent is not sent again"
        );
        assert!(events.iter().all(|event| matches!(
            event,
            PortalEvent::StoreInstall {
                stage: StoreInstallView::Downloading { .. },
                ..
            }
        )));
    }

    // ---- the worker's install job ----

    fn install_events(rig: &Rig) -> Vec<StoreInstallView> {
        rig.events
            .lock()
            .expect("events")
            .iter()
            .filter_map(|event| match event {
                PortalEvent::StoreInstall { stage, .. } => Some(stage.clone()),
                _ => None,
            })
            .collect()
    }

    fn finished(rig: &Rig) -> Vec<StoreInstallView> {
        install_events(rig)
            .into_iter()
            .filter(|stage| !matches!(stage, StoreInstallView::Downloading { .. }))
            .collect()
    }

    fn set_download(
        rig: &Rig,
        scratch: &Scratch,
        behavior: impl Fn(&Path, &mut dyn FnMut(u8)) -> Result<u64, InstallError> + Send + Sync + 'static,
    ) {
        *rig.counters.install_temp.lock().expect("temp") = Some(scratch.temporary());
        *rig.counters.download.lock().expect("download") = Some(Arc::new(behavior));
    }

    fn card_of(number: usize) -> StoreCardRef {
        StoreCardRef {
            category: "C".to_owned(),
            key: format!("k{number}"),
        }
    }

    #[test]
    fn store_ops_install_job_ends_with_done_and_the_theme_is_in_the_library() {
        let scratch = Scratch::new();
        let rig = rig(Duration::from_secs(30), None, 2);
        set_download(&rig, &scratch, |dest, progress| {
            progress(50);
            write_theme(dest, "26.10.19.0");
            Ok(1)
        });

        rig.worker.install(card_of(1), scratch.library(), params());

        wait_until("the install to end", || !finished(&rig).is_empty());
        let done = finished(&rig);
        assert_eq!(done.len(), 1);
        let StoreInstallView::Done { folder } = &done[0] else {
            panic!("expected Done, got {done:?}");
        };
        let theme = scratch.library().join(folder);
        assert!(check_theme(&theme, &app_version()).is_ok());
        assert!(matches!(read_marker(&theme), MarkerState::Store(marker) if marker.key == "k1"));
        // Done is the last thing said about the card.
        assert!(matches!(
            install_events(&rig).last(),
            Some(StoreInstallView::Done { .. })
        ));
        rig.worker.stop();
    }

    #[test]
    fn store_ops_install_of_a_card_the_index_does_not_list_fails() {
        let scratch = Scratch::new();
        let rig = rig(Duration::from_secs(30), None, 1);
        set_download(&rig, &scratch, |_, _| {
            panic!("nothing is downloaded for a card that is not listed")
        });
        rig.worker.install(card_of(7), scratch.library(), params());
        wait_until("the answer", || !finished(&rig).is_empty());
        assert_eq!(
            finished(&rig),
            [StoreInstallView::Failed(StoreInstallFailure::Download)]
        );
        assert_eq!(rig.counters.downloads.load(Ordering::SeqCst), 0);
        rig.worker.stop();
    }

    #[test]
    fn store_ops_install_second_click_on_a_card_that_installs_is_ignored() {
        let scratch = Scratch::new();
        let rig = rig(Duration::from_secs(30), None, 2);
        let (release_tx, release) = mpsc::channel::<()>();
        let release = Mutex::new(release);
        set_download(&rig, &scratch, move |dest, _| {
            release
                .lock()
                .expect("release")
                .recv_timeout(Duration::from_secs(10))
                .expect("let go");
            write_theme(dest, "26.10.19.0");
            Ok(1)
        });

        rig.worker.install(card_of(0), scratch.library(), params());
        wait_until("the download to start", || {
            rig.counters.downloads.load(Ordering::SeqCst) == 1
        });
        // Two more clicks, one while it downloads and one more after a moment.
        rig.worker.install(card_of(0), scratch.library(), params());
        thread::sleep(Duration::from_millis(50));
        rig.worker.install(card_of(0), scratch.library(), params());
        release_tx.send(()).expect("let the download go");

        wait_until("the install to end", || !finished(&rig).is_empty());
        thread::sleep(Duration::from_millis(150));
        assert_eq!(finished(&rig).len(), 1);
        assert_eq!(rig.counters.downloads.load(Ordering::SeqCst), 1);
        assert_eq!(names(&scratch.library()).len(), 1);
        rig.worker.stop();
    }

    /// A download that waits until `released` is set (at most ten seconds), then writes a whole theme.
    fn held_download(
        released: &Arc<AtomicBool>,
    ) -> impl Fn(&Path, &mut dyn FnMut(u8)) -> Result<u64, InstallError> + use<> {
        let released = Arc::clone(released);
        move |dest, _| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !released.load(Ordering::SeqCst) && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
            }
            write_theme(dest, "26.10.19.0");
            Ok(1)
        }
    }

    #[test]
    fn store_ops_runs_three_installs_and_queues_the_fourth() {
        let scratch = Scratch::new();
        let rig = rig(Duration::from_secs(30), None, 5);
        let released = Arc::new(AtomicBool::new(false));
        set_download(&rig, &scratch, held_download(&released));

        for number in 0..4 {
            rig.worker.install(card_of(number), scratch.library(), params());
        }

        wait_until("three downloads", || rig.counters.downloads.load(Ordering::SeqCst) == 3);
        thread::sleep(Duration::from_millis(150));
        assert_eq!(
            rig.counters.downloads.load(Ordering::SeqCst),
            3,
            "the fourth waits for one of the three"
        );
        assert_eq!(lock(&rig.worker.shared).installs.len(), 1);
        assert!(finished(&rig).is_empty());

        released.store(true, Ordering::SeqCst);

        wait_until("four installs", || finished(&rig).len() == 4);
        assert!(
            finished(&rig)
                .iter()
                .all(|stage| matches!(stage, StoreInstallView::Done { .. }))
        );
        assert_eq!(rig.counters.downloads_max.load(Ordering::SeqCst), MAX_INSTALLS as u32);
        assert_eq!(names(&scratch.library()).len(), 4);
        // A click on a card that waits or installs is ignored.
        rig.worker.stop();
    }

    #[test]
    fn store_ops_a_click_on_a_waiting_or_installing_card_is_ignored() {
        let scratch = Scratch::new();
        let rig = rig(Duration::from_secs(30), None, 5);
        let released = Arc::new(AtomicBool::new(false));
        set_download(&rig, &scratch, held_download(&released));
        for number in 0..4 {
            rig.worker.install(card_of(number), scratch.library(), params());
        }
        wait_until("three downloads", || rig.counters.downloads.load(Ordering::SeqCst) == 3);

        // Card 0 installs, card 3 waits.
        rig.worker.install(card_of(0), scratch.library(), params());
        rig.worker.install(card_of(3), scratch.library(), params());

        assert_eq!(
            lock(&rig.worker.shared).installs.len(),
            1,
            "no second entry for the waiting card"
        );
        assert_eq!(lock(&rig.worker.shared).installing.len(), MAX_INSTALLS);
        released.store(true, Ordering::SeqCst);
        wait_until("four installs", || finished(&rig).len() == 4);
        thread::sleep(Duration::from_millis(150));
        assert_eq!(finished(&rig).len(), 4);
        assert_eq!(rig.counters.downloads.load(Ordering::SeqCst), 4);
        rig.worker.stop();
    }

    #[test]
    fn store_ops_waiting_installs_are_bounded() {
        let scratch = Scratch::new();
        let total = MAX_INSTALLS + MAX_WAITING_INSTALLS + 2;
        let rig = rig(Duration::from_secs(30), None, total);
        let released = Arc::new(AtomicBool::new(false));
        set_download(&rig, &scratch, held_download(&released));
        for number in 0..MAX_INSTALLS {
            rig.worker.install(card_of(number), scratch.library(), params());
        }
        wait_until("the running installs", || {
            rig.counters.downloads.load(Ordering::SeqCst) == MAX_INSTALLS as u32
        });

        for number in MAX_INSTALLS..MAX_INSTALLS + MAX_WAITING_INSTALLS {
            rig.worker.install(card_of(number), scratch.library(), params());
        }
        assert_eq!(lock(&rig.worker.shared).installs.len(), MAX_WAITING_INSTALLS);
        assert!(finished(&rig).is_empty(), "every request so far is running or waiting");

        // The next request ends Failed at once and takes no place in the queue.
        let beyond = MAX_INSTALLS + MAX_WAITING_INSTALLS;
        rig.worker.install(card_of(beyond), scratch.library(), params());

        assert_eq!(
            finished(&rig),
            [StoreInstallView::Failed(StoreInstallFailure::Download)]
        );
        assert_eq!(lock(&rig.worker.shared).installs.len(), MAX_WAITING_INSTALLS);
        // The worker ends after what runs; the waiting ones are dropped with it.
        rig.worker.stop();
        released.store(true, Ordering::SeqCst);
        wait_until("the running installs to end", || {
            lock(&rig.worker.shared).installing.is_empty()
        });
    }

    /// Eight folder names shaped like an install key: 25 characters of A-Z, a-z and 0-9.
    fn key(letter: char) -> String {
        letter.to_string().repeat(KEY_LENGTH)
    }

    #[test]
    fn store_ops_cleans_only_leftovers_named_like_an_install() {
        let scratch = Scratch::new();
        let (library, temporary) = (scratch.library(), scratch.temporary());
        let leftover_key = key('A');
        let installed_key = key('b');
        let mut kept_library = vec![
            installed_key.clone(),                          // an installed theme named like a key
            "Real Theme".to_owned(),                        // a real theme folder
            format!("{}.tmp", "c".repeat(KEY_LENGTH - 1)),  // 24 characters
            format!("{}.tmp", "d".repeat(KEY_LENGTH + 1)),  // 26 characters
            format!("{}_.tmp", "e".repeat(KEY_LENGTH - 1)), // another character
            format!("{}.TMP", key('f')),                    // another case of the suffix
            "abc.tmp".to_owned(),
        ];
        let mut kept_temporary = vec![
            "g".repeat(KEY_LENGTH - 1),
            "h".repeat(KEY_LENGTH + 1),
            format!("{}-", "i".repeat(KEY_LENGTH - 1)),
            "Preview-Cat-Key-live.gif".to_owned(), // a preview file
        ];
        for name in &kept_library {
            fs::create_dir_all(library.join(name).join("inside")).expect("folder");
        }
        for name in &kept_temporary[..3] {
            fs::create_dir_all(temporary.join(name)).expect("folder");
        }
        fs::create_dir_all(&temporary).expect("temporary");
        fs::write(temporary.join(&kept_temporary[3]), b"x").expect("preview file");
        // A file named like a leftover is not a folder and is left alone.
        let file_like = format!("{}.tmp", key('j'));
        fs::write(library.join(&file_like), b"x").expect("file");
        kept_library.push(file_like);
        let file_key = key('k');
        fs::write(temporary.join(&file_key), b"x").expect("file");
        kept_temporary.push(file_key);
        // The leftovers.
        fs::create_dir_all(temporary.join(&leftover_key).join("deep")).expect("leftover");
        fs::write(temporary.join(&leftover_key).join("deep").join("a.bin"), b"x").expect("leftover file");
        let staged = format!("{}.tmp", key('L'));
        fs::create_dir_all(library.join(&staged)).expect("leftover");
        let recycled = Mutex::new(Vec::new());

        let cleared = clean_leftovers(&library, Some(&temporary), &|path| {
            recycled.lock().expect("recycled").push(path.to_path_buf());
            Ok(())
        });

        assert_eq!(cleared, 2);
        assert!(
            !temporary.join(&leftover_key).exists(),
            "the download leftover is deleted"
        );
        assert_eq!(
            *recycled.lock().expect("recycled"),
            [library.join(&staged)],
            "only the staging leftover goes to the bin"
        );
        kept_library.sort();
        kept_temporary.sort();
        let mut library_now = names(&library);
        library_now.retain(|name| *name != staged);
        assert_eq!(library_now, kept_library, "every other library name is still there");
        assert_eq!(
            names(&temporary),
            kept_temporary,
            "every other download name is still there"
        );
        assert!(
            library.join(&installed_key).join("inside").is_dir(),
            "an installed theme keeps its content"
        );
        // Nothing to clear is not an error, and neither is a missing folder.
        assert_eq!(clean_leftovers(&scratch.0.join("none"), None, &|_| Ok(())), 0);
    }

    #[test]
    fn store_ops_a_leftover_that_cannot_be_recycled_stays_and_is_not_counted() {
        let scratch = Scratch::new();
        let staged = library_folder_with_staging(&scratch);
        let cleared = clean_leftovers(&scratch.library(), None, &|_| Err("the bin is full".to_owned()));
        assert_eq!(cleared, 0);
        assert!(scratch.library().join(staged).exists());
    }

    fn library_folder_with_staging(scratch: &Scratch) -> String {
        let staged = format!("{}.tmp", key('M'));
        fs::create_dir_all(scratch.library().join(&staged)).expect("staging folder");
        staged
    }

    #[test]
    fn store_ops_leftovers_are_cleared_before_an_install_starts_and_not_while_another_runs() {
        let scratch = Scratch::new();
        let (library, temporary) = (scratch.library(), scratch.temporary());
        let (old_download, old_staging) = (temporary.join(key('N')), library.join(format!("{}.tmp", key('O'))));
        let (live_download, live_staging) = (temporary.join(key('P')), library.join(format!("{}.tmp", key('Q'))));
        for folder in [&old_download, &old_staging] {
            fs::create_dir_all(folder).expect("leftover");
        }
        let rig = rig(Duration::from_secs(30), None, 3);
        let released = Arc::new(AtomicBool::new(false));
        // What each download saw when it started: the interrupted install's folders, and the running install's.
        let seen: Arc<Mutex<Vec<(bool, bool)>>> = Arc::new(Mutex::new(Vec::new()));
        set_download(&rig, &scratch, {
            let (released, seen) = (Arc::clone(&released), Arc::clone(&seen));
            let (old, live) = (old_download.clone(), live_download.clone());
            move |dest, progress| {
                seen.lock().expect("seen").push((old.exists(), live.exists()));
                held_download(&released)(dest, progress)
            }
        });

        rig.worker.install(card_of(0), library.clone(), params());
        wait_until("the first download", || {
            rig.counters.downloads.load(Ordering::SeqCst) == 1
        });
        // Folders that look like leftovers while an install runs belong to a running install and stay.
        for folder in [&live_download, &live_staging] {
            fs::create_dir_all(folder).expect("running install folder");
        }
        rig.worker.install(card_of(1), library.clone(), params());
        wait_until("the second download", || {
            rig.counters.downloads.load(Ordering::SeqCst) == 2
        });

        assert_eq!(
            *seen.lock().expect("seen"),
            [(false, false), (false, true)],
            "the interrupted install's folder was gone before the first download, the running one's stayed for the second"
        );
        assert!(!old_staging.exists(), "the library leftover was recycled");
        assert_eq!(*rig.counters.recycled.lock().expect("recycled"), [old_staging]);
        assert!(live_download.exists() && live_staging.exists());
        released.store(true, Ordering::SeqCst);
        wait_until("both installs", || finished(&rig).len() == 2);
        rig.worker.stop();
    }

    #[test]
    fn store_ops_telemetry_writes_share_the_base_of_the_telemetry_module() {
        assert_eq!(telemetry_base(), telemetry::writes_base());
        #[cfg(not(feature = "crash-test"))]
        assert_eq!(telemetry_base(), SOFERITY);
        #[cfg(feature = "crash-test")]
        assert_eq!(telemetry_base(), "https://127.0.0.1:9");
    }

    /// The crash-test build: the Download and the Search post go to the closed local address, so each fails in the HTTP request and
    /// nothing reaches a server (T-05-132).
    #[test]
    #[cfg(feature = "crash-test")]
    fn store_ops_the_crash_test_build_sends_the_download_and_search_posts_to_the_closed_address() {
        let store = SystemStore::new("");
        let identity = "3d3b197b-1833-4444-906f-41ddf733783b";
        let payload = DownloadTelemetry {
            app_version: "26.12.3.1".to_owned(),
            wallpaper_title: "Key".to_owned(),
            wallpaper_version: "1.0.0.0".to_owned(),
            wallpaper_location: "C/Key".to_owned(),
            wallpaper_app_version: "26.12.3.1".to_owned(),
        };
        let download = store.post_download(&payload, identity);
        assert!(
            matches!(download, Err(DownloadPostError::Http(_))),
            "the Download post fails locally: {download:?}"
        );
        let search = store.post_search(&search_payload(SearchPageView::Store, "query"), identity);
        assert!(
            matches!(search, Err(DownloadPostError::Http(_))),
            "the Search post fails locally: {search:?}"
        );
    }

    #[test]
    fn store_ops_a_staging_folder_of_a_create_is_never_a_leftover() {
        let scratch = Scratch::new();
        let library = scratch.library();
        let creating = library.join(format!("{}.tmp", key('S')));
        fs::create_dir_all(&creating).expect("staging folder");
        fs::write(creating.join(CREATE_MARKER), b"").expect("marker");
        let recycled = Mutex::new(Vec::new());

        let cleared = clean_leftovers(&library, None, &|path| {
            recycled.lock().expect("recycled").push(path.to_path_buf());
            Ok(())
        });

        assert_eq!(cleared, 0);
        assert!(recycled.lock().expect("recycled").is_empty());
        assert!(creating.is_dir());
    }

    #[test]
    fn store_ops_leftovers_stay_while_the_theme_worker_uses_the_library() {
        let scratch = Scratch::new();
        let library = scratch.library();
        let staging = library.join(format!("{}.tmp", key('R')));
        fs::create_dir_all(&staging).expect("staging folder of an import");
        let rig = rig(Duration::from_secs(30), None, 3);
        let busy = Arc::new(AtomicBool::new(true));
        rig.worker.set_library_busy({
            let busy = Arc::clone(&busy);
            Arc::new(move || busy.load(Ordering::SeqCst))
        });
        set_download(&rig, &scratch, |dest, _| {
            write_theme(dest, "26.10.19.0");
            Ok(1)
        });

        rig.worker.install(card_of(0), library.clone(), params());
        wait_until("the first install", || finished(&rig).len() == 1);
        assert!(
            rig.counters.recycled.lock().expect("recycled").is_empty(),
            "nothing is cleared while the theme worker is busy"
        );

        busy.store(false, Ordering::SeqCst);
        rig.worker.install(card_of(1), library.clone(), params());
        wait_until("the second install", || finished(&rig).len() == 2);
        assert_eq!(*rig.counters.recycled.lock().expect("recycled"), [staging]);
        rig.worker.stop();
    }

    #[test]
    fn store_ops_install_does_not_stop_the_cards_of_the_page() {
        let scratch = Scratch::new();
        let rig = rig(Duration::from_secs(30), None, 4);
        let (release_tx, release) = mpsc::channel::<()>();
        let release = Mutex::new(release);
        set_download(&rig, &scratch, move |dest, _| {
            release
                .lock()
                .expect("release")
                .recv_timeout(Duration::from_secs(10))
                .expect("let go");
            write_theme(dest, "26.10.19.0");
            Ok(1)
        });

        rig.worker.install(card_of(0), scratch.library(), params());
        wait_until("the download to start", || {
            rig.counters.downloads.load(Ordering::SeqCst) == 1
        });
        rig.worker.cards(refs(1..4), params());

        wait_until("the cards to be answered during the install", || {
            card_events(&rig).len() == 3
        });
        assert!(finished(&rig).is_empty(), "the install is still running");
        release_tx.send(()).expect("let the download go");
        wait_until("the install to end", || !finished(&rig).is_empty());
        rig.worker.stop();
    }

    #[test]
    fn store_ops_install_keeps_the_worker_alive_until_it_ends() {
        let scratch = Scratch::new();
        // The worker would end 60 ms after its last job.
        let rig = rig(Duration::from_millis(60), None, 1);
        let (release_tx, release) = mpsc::channel::<()>();
        let release = Mutex::new(release);
        set_download(&rig, &scratch, move |dest, _| {
            release
                .lock()
                .expect("release")
                .recv_timeout(Duration::from_secs(10))
                .expect("let go");
            write_theme(dest, "26.10.19.0");
            Ok(1)
        });

        rig.worker.install(card_of(0), scratch.library(), params());
        wait_until("the download to start", || {
            rig.counters.downloads.load(Ordering::SeqCst) == 1
        });
        thread::sleep(Duration::from_millis(400));
        assert!(lock(&rig.worker.shared).running, "the worker waits for the install");

        release_tx.send(()).expect("let the download go");
        wait_until("the install to end", || !finished(&rig).is_empty());
        wait_until("the worker to end", || !lock(&rig.worker.shared).running);
    }

    #[test]
    fn store_ops_install_a_failed_install_can_be_asked_for_again() {
        let scratch = Scratch::new();
        let rig = rig(Duration::from_secs(30), None, 1);
        let attempts = Arc::new(AtomicU32::new(0));
        set_download(&rig, &scratch, {
            let attempts = Arc::clone(&attempts);
            move |dest, _| {
                if attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                    return Err(InstallError::Http(sucrose_http::HttpError::Status(500)));
                }
                write_theme(dest, "26.10.19.0");
                Ok(1)
            }
        });

        rig.worker.install(card_of(0), scratch.library(), params());
        wait_until("the first answer", || finished(&rig).len() == 1);
        assert_eq!(
            finished(&rig),
            [StoreInstallView::Failed(StoreInstallFailure::Download)]
        );
        rig.worker.install(card_of(0), scratch.library(), params());

        wait_until("the second answer", || finished(&rig).len() == 2);
        assert!(matches!(finished(&rig)[1], StoreInstallView::Done { .. }));
        rig.worker.stop();
    }

    // ----- the busy state ends where the answer is delivered (SVC-08) -----

    /// The worker the report of a test asks: set once the worker exists (the report is made first).
    type Slot = Arc<std::sync::OnceLock<std::sync::Weak<StoreWorker>>>;

    fn asked(slot: &Slot) -> Arc<StoreWorker> {
        slot.get()
            .and_then(std::sync::Weak::upgrade)
            .expect("the worker exists")
    }

    /// One answer as the report of a test saw it: the event, whether it came with the job's hold (the job's last answer), what the
    /// clear gate ([`StoreWorker::busy`]) said once the hold was dropped, and whether no install was still running then.
    type Seen = Arc<Mutex<Vec<(PortalEvent, bool, bool, bool)>>>;

    /// A request of the Portal a test sends to the worker.
    type Ask<'a> = Box<dyn Fn(&StoreWorker) + 'a>;

    /// A worker whose report plays the service's main loop: it handles each answer at once (drops the hold that came with it) and
    /// then takes the Portal's next request, a Clear Store Cache, which asks the worker whether it is busy. That happens on the
    /// thread that sent the answer while it is still inside `report`, so nothing that thread does after sending can have run yet.
    fn handling_worker(cards: usize, idle: Duration) -> (Arc<StoreWorker>, Seen) {
        let counters = Arc::new(Counters::default());
        *counters.info.lock().expect("info") = Some(theme_info());
        let made = Arc::clone(&counters);
        let make: Arc<Make> = Arc::new(move |_| {
            Box::new(Fake {
                counters: Arc::clone(&made),
                gate: None,
                cards,
            })
        });
        let slot: Slot = Arc::default();
        let seen: Seen = Arc::default();
        let report: Arc<Report> = {
            let (slot, seen) = (Arc::clone(&slot), Arc::clone(&seen));
            Arc::new(move |event, hold| {
                let last = hold.is_some();
                drop(hold);
                let worker = asked(&slot);
                let busy = worker.busy();
                let no_install = lock(&worker.shared).installing.is_empty();
                seen.lock()
                    .expect("the answers are writable")
                    .push((event, last, busy, no_install));
            })
        };
        let worker = Arc::new(StoreWorker::with_idle(make, report, idle));
        slot.set(Arc::downgrade(&worker)).expect("the slot is set once");
        (worker, seen)
    }

    fn lasts(seen: &Seen) -> usize {
        seen.lock()
            .expect("readable")
            .iter()
            .filter(|(_, last, _, _)| *last)
            .count()
    }

    #[test]
    fn store_ops_a_portal_that_has_a_jobs_answer_is_not_told_busy_for_it() {
        let scratch = Scratch::new();
        let (worker, seen) = handling_worker(2, Duration::from_secs(30));

        // One job at a time, as a Portal that waits for each answer: nothing else waits when a job's last answer comes.
        let jobs: [Ask<'_>; 5] = [
            Box::new(|worker| worker.refresh(params())),
            Box::new(|worker| worker.preview(card_of(0), params())),
            Box::new(|worker| worker.cards(refs(0..2), params())),
            Box::new(|worker| {
                worker.report(
                    card(),
                    ReportReasonView::Nudity,
                    "someone@example.com".to_owned(),
                    "It breaks the rules.".to_owned(),
                    params(),
                );
            }),
            // A card the index does not list: the install ends Failed at once, nothing is downloaded.
            Box::new(|worker| worker.install(card_of(7), scratch.library(), params())),
        ];
        for (index, job) in jobs.iter().enumerate() {
            job(&worker);
            wait_until("the job's last answer", || lasts(&seen) == index + 1);
        }
        worker.stop();

        let seen = seen.lock().expect("readable").clone();
        let last_events: Vec<&PortalEvent> = seen
            .iter()
            .filter(|(_, last, _, _)| *last)
            .map(|(event, _, _, _)| event)
            .collect();
        assert!(
            matches!(
                last_events.as_slice(),
                [
                    PortalEvent::StoreIndex(_),
                    PortalEvent::StorePreview { .. },
                    PortalEvent::StoreCard { .. },
                    PortalEvent::Report(ReportStateView::Sent),
                    PortalEvent::StoreInstall {
                        stage: StoreInstallView::Failed(_),
                        ..
                    },
                ]
            ),
            "only each job's last answer carries its hold: {last_events:?}"
        );
        assert!(
            matches!(&last_events[2], PortalEvent::StoreCard { card, .. } if card.key == "k1"),
            "the hold goes with the last card of the batch"
        );
        assert_eq!(
            seen.iter().filter(|(_, last, _, _)| !last).count(),
            3,
            "the first card, Checking and Sending come before their job's last answer: {seen:?}"
        );
        assert!(
            seen.iter().filter(|(_, last, _, _)| *last).all(|(_, _, busy, _)| !busy),
            "a clear right after a job's last answer is not Busy: {seen:?}"
        );
        assert!(
            seen.iter().filter(|(_, last, _, _)| !last).all(|(_, _, busy, _)| *busy),
            "a clear between a job's answers is Busy, the job still runs: {seen:?}"
        );
        assert!(
            seen.iter().all(|(_, _, _, no_install)| *no_install),
            "an install's card is gone from the running installs before its answer: {seen:?}"
        );
    }

    /// A clear the service takes before it has handled a job's last answer is still Busy (an installed theme's Auto Start has not
    /// run yet): the job counts after the worker thread has ended, until the hold its answer carries is dropped.
    #[test]
    fn store_ops_a_job_is_busy_until_the_service_has_handled_its_last_answer() {
        let counters = Arc::new(Counters::default());
        let made = Arc::clone(&counters);
        let make: Arc<Make> = Arc::new(move |_| {
            Box::new(Fake {
                counters: Arc::clone(&made),
                gate: None,
                cards: 1,
            })
        });
        let kept: Arc<Mutex<Vec<BusyHold>>> = Arc::default();
        let sink = Arc::clone(&kept);
        let worker = StoreWorker::with_idle(
            make,
            Arc::new(move |_, hold| sink.lock().expect("the holds are writable").extend(hold)),
            Duration::from_millis(50),
        );

        worker.preview(card_of(0), params());
        assert!(worker.busy(), "busy from the moment it is asked for");
        wait_until("the answer and the idle end", || {
            kept.lock().expect("readable").len() == 1 && !lock(&worker.shared).running
        });
        assert!(worker.busy(), "the service has not handled the answer yet");
        kept.lock().expect("readable").clear();
        assert!(!worker.busy(), "handled: the job no longer counts");
    }
}
