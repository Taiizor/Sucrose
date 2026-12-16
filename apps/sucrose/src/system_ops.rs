//! The system worker (SVC-07, Round D): a thread that exists only while a System job is queued or running and ends after the last
//! one (D-008, module name `system`). Its jobs run one after the other in the order they were queued; each is answered with a
//! [`PortalEvent::System`]. The jobs are the log bundle, Clear Logs, the settings backup and the reading of a restore (SVC-08: the worker
//! only reads and checks the backup, the service's main loop applies it), the three clears of the cache, the store cache and the
//! library, and the folder sizes of the System page (answered with [`PortalEvent::SystemSizes`], one job at a time: a sizes request
//! that finds one queued or running is answered by it).

use std::{
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::SystemTime,
};

use sucrose_ipc::portal::{
    MAX_PATH_TEXT, PortalEvent, RestoreSourceView, SystemActionView, SystemFailureView, SystemOutcomeView,
    SystemResultView,
};
use sucrose_platform::PlatformError;

use crate::{
    backup::{self, BackupFailure, RestoreFailure, RestoreSet},
    busy::{BusyCount, BusyHold},
    clean::{self, Emptied, LibraryRefused},
    logs::{self, BundleFailure, BundleOutcome},
    modules::{module_off, start_module},
    service::OsBin,
    theme_ops::ThemeDirs,
};

/// How many jobs may wait; a request past that is refused at once.
const MAX_QUEUED: usize = 16;

/// What the worker (or the main loop itself) hands to the service's main thread.
#[derive(Debug)]
pub enum SystemReport {
    /// A job that ended: the answer goes to the Portal as it is.
    Answer(Box<PortalEvent>),
    /// A restore that was read and checked, or why it was refused: the main loop applies the first and answers the second.
    Restore(Result<Box<RestoreSet>, RestoreFailure>),
    /// A reset the main loop asked itself to apply, so a reset and a restore end in the same place. It comes with a hold of the
    /// worker ([`SystemWorker::hold`]): until the loop has applied it, a restore, a reset or a clear is Busy as for a job.
    Reset,
}

impl From<PortalEvent> for SystemReport {
    fn from(event: PortalEvent) -> Self {
        Self::Answer(Box::new(event))
    }
}

/// What a restore reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreSource {
    /// A backup zip.
    Zip(PathBuf),
    /// A classic C# backup folder.
    Folder(PathBuf),
}

/// One piece of System work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemJob {
    /// Write the log bundle of the data folder `data_dir` at `dest` ([`logs::write_bundle`]).
    Bundle {
        /// The data folder.
        data_dir: PathBuf,
        /// Where the zip goes: an absolute path the person chose.
        dest: PathBuf,
    },
    /// Delete the log files of `log_dir` except those in `keep` ([`logs::clear_plan`], [`logs::clear_logs`]).
    ClearLogs {
        /// The log folder.
        log_dir: PathBuf,
        /// The names of the files of the processes that run now.
        keep: Vec<String>,
    },
    /// Write the settings backup of the data folder `data_dir` at `dest` ([`backup::write_backup`]).
    Backup {
        /// The data folder.
        data_dir: PathBuf,
        /// Where the zip goes: an absolute path the person chose.
        dest: PathBuf,
    },
    /// Read and check a backup ([`backup::read_backup_zip`], [`backup::read_classic_folder`]); nothing is changed.
    Restore {
        /// The data folder.
        data_dir: PathBuf,
        /// What to read.
        source: RestoreSource,
    },
    /// Clear Cache: delete everything inside `cache_dir` ([`clean::clear_cache`]). The main loop has stopped the wallpapers.
    ClearCache {
        /// The cache folder.
        cache_dir: PathBuf,
    },
    /// Clear Store Cache: delete everything inside `Store` of `cache_dir` ([`clean::clear_store`]).
    ClearStore {
        /// The cache folder.
        cache_dir: PathBuf,
    },
    /// Clear Library: move every theme folder of `library` to the recycle bin and delete the themes' property copies
    /// ([`clean::clear_library`]). The main loop has stopped the wallpapers and emptied the selection.
    ClearLibrary {
        /// The library folder.
        library: PathBuf,
        /// The folder with the per-theme property caches (`Cache/Properties`).
        properties_cache: Option<PathBuf>,
        /// The folder with the working copies of the property files (`<data>/Properties`).
        properties: Option<PathBuf>,
        /// The data folder, which a library may not hold.
        data_dir: Option<PathBuf>,
    },
    /// Measure the folders the System page shows ([`clean::sizes`]).
    Sizes {
        /// The log folder.
        log_dir: Option<PathBuf>,
        /// The cache folder.
        cache_dir: Option<PathBuf>,
        /// The library folder.
        library: Option<PathBuf>,
        /// The names of the files of the processes that run now (they are not clearable).
        keep: Vec<String>,
    },
}

impl SystemJob {
    /// The action this job answers as; the sizes job has none (it answers [`PortalEvent::SystemSizes`]).
    #[must_use]
    pub const fn action(&self) -> Option<SystemActionView> {
        Some(match self {
            Self::Bundle { .. } => SystemActionView::LogBundle,
            Self::ClearLogs { .. } => SystemActionView::ClearLogs,
            Self::Backup { .. } => SystemActionView::Backup,
            Self::Restore { .. } => SystemActionView::Restore,
            Self::ClearCache { .. } => SystemActionView::ClearCache,
            Self::ClearStore { .. } => SystemActionView::ClearStore,
            Self::ClearLibrary { .. } => SystemActionView::ClearLibrary,
            Self::Sizes { .. } => return None,
        })
    }
}

/// The destination of a log bundle a Portal or the tray named: `Some` only for an absolute path of at most [`MAX_PATH_TEXT`] bytes
/// (T-05-127); anything else is refused before any write.
#[must_use]
pub fn accepted_destination(text: &str) -> Option<PathBuf> {
    let path = Path::new(text);
    (!text.is_empty() && text.len() <= MAX_PATH_TEXT && path.is_absolute()).then(|| path.to_path_buf())
}

/// The job that bundles the logs of the data folder at the path `text` (a Portal's request or the tray's save dialog): `None` for a
/// path that is refused or when the OS names no data folder.
#[must_use]
pub fn bundle_job(text: &str) -> Option<SystemJob> {
    Some(SystemJob::Bundle {
        data_dir: sucrose_core::paths::data_dir()?,
        dest: accepted_destination(text)?,
    })
}

/// The job that backs up the settings of the data folder at the path `text`: `None` for a path that is refused or when the OS names no
/// data folder.
#[must_use]
pub fn backup_job(text: &str) -> Option<SystemJob> {
    Some(SystemJob::Backup {
        data_dir: sucrose_core::paths::data_dir()?,
        dest: accepted_destination(text)?,
    })
}

/// The job that reads the backup `source` names: `None` for a path that is refused or when the OS names no data folder.
#[must_use]
pub fn restore_job(source: &RestoreSourceView) -> Option<SystemJob> {
    let source = match source {
        RestoreSourceView::Zip(text) => RestoreSource::Zip(accepted_destination(text)?),
        RestoreSourceView::ClassicFolder(text) => RestoreSource::Folder(accepted_destination(text)?),
    };
    Some(SystemJob::Restore {
        data_dir: sucrose_core::paths::data_dir()?,
        source,
    })
}

/// The answer of a job that did not run because something else holds what it needs.
#[must_use]
pub fn busy(action: SystemActionView) -> PortalEvent {
    PortalEvent::System(SystemResultView {
        action,
        outcome: SystemOutcomeView::Failed(SystemFailureView::Busy),
    })
}

/// The answer of a job that ended without a file: `Done` with nothing to show.
#[must_use]
pub fn done(action: SystemActionView) -> PortalEvent {
    PortalEvent::System(SystemResultView {
        action,
        outcome: SystemOutcomeView::Done { bytes: 0, path: None },
    })
}

/// The answer of a restore that was refused or failed.
#[must_use]
pub fn failed(action: SystemActionView, failure: SystemFailureView) -> PortalEvent {
    PortalEvent::System(SystemResultView {
        action,
        outcome: SystemOutcomeView::Failed(failure),
    })
}

/// The job that clears the log folder now, keeping the files of the processes that run now (`portal_connected`, the renderer
/// `running_slots`): `None` when the OS names no data folder.
#[must_use]
pub fn clear_job(now: SystemTime, portal_connected: bool, running_slots: &[u8]) -> Option<SystemJob> {
    Some(SystemJob::ClearLogs {
        log_dir: sucrose_core::paths::log_dir()?,
        keep: logs::current_run_files(&logs::utc_date(now), portal_connected, running_slots),
    })
}

/// The job that clears the cache folder: `None` when the OS names no data folder.
#[must_use]
pub fn clear_cache_job() -> Option<SystemJob> {
    Some(SystemJob::ClearCache {
        cache_dir: sucrose_core::paths::cache_dir()?,
    })
}

/// The job that clears the store cache: `None` when the OS names no data folder.
#[must_use]
pub fn clear_store_job() -> Option<SystemJob> {
    Some(SystemJob::ClearStore {
        cache_dir: sucrose_core::paths::cache_dir()?,
    })
}

/// The job that clears the library at `library` (the folder the settings name).
#[must_use]
pub fn clear_library_job(library: PathBuf) -> SystemJob {
    SystemJob::ClearLibrary {
        library,
        properties_cache: sucrose_core::paths::properties_cache_dir(),
        properties: sucrose_core::paths::properties_dir(),
        data_dir: sucrose_core::paths::data_dir(),
    }
}

/// The job that measures the folders for the System page: the log and cache folders of the data folder and `library`; the log
/// files of the processes that run now (`portal_connected`, the renderer `running_slots`) are not clearable.
#[must_use]
pub fn sizes_job(now: SystemTime, portal_connected: bool, running_slots: &[u8], library: Option<PathBuf>) -> SystemJob {
    SystemJob::Sizes {
        log_dir: sucrose_core::paths::log_dir(),
        cache_dir: sucrose_core::paths::cache_dir(),
        library,
        keep: logs::current_run_files(&logs::utc_date(now), portal_connected, running_slots),
    }
}

/// The answer to a job that was refused before it was queued (a bad destination).
#[must_use]
pub fn refused(action: SystemActionView) -> PortalEvent {
    PortalEvent::System(SystemResultView {
        action,
        outcome: SystemOutcomeView::Failed(SystemFailureView::Other),
    })
}

/// How a cleared folder ends: the bytes freed, or an access failure when something stayed and nothing was freed.
fn emptied_outcome(emptied: Emptied) -> SystemOutcomeView {
    if emptied.failed > 0 && emptied.bytes == 0 {
        SystemOutcomeView::Failed(SystemFailureView::Access)
    } else {
        SystemOutcomeView::Done {
            bytes: emptied.bytes,
            path: None,
        }
    }
}

/// Runs one job on the calling thread and answers it.
fn execute(job: SystemJob) -> SystemReport {
    // The sizes job has no action: it answers the sizes themselves.
    let Some(action) = job.action() else {
        let measured = match &job {
            SystemJob::Sizes {
                log_dir,
                cache_dir,
                library,
                keep,
            } => clean::sizes(log_dir.as_deref(), cache_dir.as_deref(), library.as_deref(), keep),
            _ => clean::SystemSizes::default(),
        };
        tracing::debug!("system sizes measured");
        return PortalEvent::SystemSizes(measured.into()).into();
    };
    let outcome = match job {
        SystemJob::Sizes { .. } => SystemOutcomeView::Failed(SystemFailureView::Other),
        SystemJob::ClearCache { cache_dir } => emptied_outcome(clean::clear_cache(&cache_dir)),
        SystemJob::ClearStore { cache_dir } => emptied_outcome(clean::clear_store(&cache_dir)),
        SystemJob::ClearLibrary {
            library,
            properties_cache,
            properties,
            data_dir,
        } => {
            let dirs = ThemeDirs {
                library: library.clone(),
                properties_cache,
                properties,
            };
            match clean::clear_library(&library, &dirs, &OsBin, data_dir.as_deref()) {
                Ok(cleared) if cleared.failed > 0 && cleared.themes == 0 => {
                    SystemOutcomeView::Failed(SystemFailureView::Access)
                }
                // The answer's `bytes` is the number of themes moved (SystemActionView::ClearLibrary).
                Ok(cleared) => SystemOutcomeView::Done {
                    bytes: u64::from(cleared.themes),
                    path: None,
                },
                Err(LibraryRefused::Unsafe) => SystemOutcomeView::Failed(SystemFailureView::Other),
            }
        }
        SystemJob::Restore { data_dir, source } => {
            let read = match source {
                RestoreSource::Zip(path) => backup::read_backup_zip(&path, &data_dir),
                RestoreSource::Folder(path) => backup::read_classic_folder(&path, &data_dir),
            };
            if let Err(failure) = &read {
                tracing::warn!(reason = failure.reason(), "restore refused");
            }
            return SystemReport::Restore(read.map(Box::new));
        }
        SystemJob::Backup { data_dir, dest } => match backup::write_backup(&data_dir, &dest) {
            Ok(bytes) => SystemOutcomeView::Done {
                bytes,
                path: Some(dest.to_string_lossy().into_owned()),
            },
            Err(BackupFailure::Access) => SystemOutcomeView::Failed(SystemFailureView::Access),
            Err(BackupFailure::Other) => SystemOutcomeView::Failed(SystemFailureView::Other),
        },
        SystemJob::Bundle { data_dir, dest } => match logs::write_bundle(&data_dir, &dest) {
            BundleOutcome::Written { bytes } => SystemOutcomeView::Done {
                bytes,
                path: Some(dest.to_string_lossy().into_owned()),
            },
            BundleOutcome::Failed(BundleFailure::Access) => SystemOutcomeView::Failed(SystemFailureView::Access),
            BundleOutcome::Failed(BundleFailure::Other) => SystemOutcomeView::Failed(SystemFailureView::Other),
        },
        SystemJob::ClearLogs { log_dir, keep } => {
            let cleared = logs::clear_logs(&logs::clear_plan(&log_dir, &keep));
            if cleared.failed > 0 && cleared.bytes == 0 {
                SystemOutcomeView::Failed(SystemFailureView::Access)
            } else {
                SystemOutcomeView::Done {
                    bytes: cleared.bytes,
                    path: None,
                }
            }
        }
    };
    PortalEvent::System(SystemResultView { action, outcome }).into()
}

/// Where the worker's answers go (the service's main thread). A job other than the sizes sends its answer with its hold: the job
/// counts as busy until the main loop has handled the answer and dropped the hold ([`crate::busy`]).
type Report = dyn Fn(SystemReport, Option<BusyHold>) + Send + Sync;

/// How the worker runs one job.
type Runner = dyn Fn(SystemJob) -> SystemReport + Send + Sync;

struct State {
    /// Whether a worker thread exists.
    running: bool,
    /// Whether the service is closing: the worker ends after its current job and drops the rest.
    stopping: bool,
    /// The jobs that wait for their turn, oldest first, each with its hold (none for the sizes).
    queue: VecDeque<(SystemJob, Option<BusyHold>)>,
    /// Whether a sizes job is queued or runs: a sizes request that finds it so is answered by that job (the Portal asks every 3 s).
    sizes_pending: bool,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What [`SystemWorker::queue`] did with a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Queued {
    /// The job waits for its turn (or runs).
    Taken,
    /// The queue is full or the thread cannot start; the job was dropped.
    Refused,
    /// The worker is closing and takes no new work.
    Closing,
}

/// The system worker as the service holds it. No thread exists until a job is queued, and none after the last job.
#[derive(Clone)]
pub struct SystemWorker {
    state: Arc<Mutex<State>>,
    report: Arc<Report>,
    runner: Arc<Runner>,
    /// The jobs other than sizes that are queued, run, or have an answer the main loop has not handled yet, and the resets the
    /// main loop has not applied yet.
    busy: BusyCount,
}

impl SystemWorker {
    /// A worker that sends every answer to `report`. No thread exists yet.
    pub fn new(report: Arc<Report>) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                running: false,
                stopping: false,
                queue: VecDeque::new(),
                sizes_pending: false,
            })),
            report,
            runner: Arc::new(execute),
            busy: BusyCount::default(),
        }
    }

    /// The same worker running its jobs through `runner` (tests).
    #[cfg(test)]
    fn with_runner(report: Arc<Report>, runner: Arc<Runner>) -> Self {
        Self {
            runner,
            ..Self::new(report)
        }
    }

    /// Queues `job`; the thread starts when none runs. Jobs run in the order they were queued, one at a time. A sizes job that finds
    /// another one queued or running is not queued again: that one answers.
    pub fn queue(&self, job: SystemJob) -> Queued {
        let mut state = lock(&self.state);
        if state.stopping {
            return Queued::Closing;
        }
        let sizes = job.action().is_none();
        if sizes && state.sizes_pending {
            return Queued::Taken;
        }
        if state.queue.len() >= MAX_QUEUED {
            tracing::warn!("system job refused, the queue is full");
            return Queued::Refused;
        }
        // A job other than the sizes is busy from here until the main loop has handled its answer.
        let hold = (!sizes).then(|| self.busy.hold());
        state.queue.push_back((job, hold));
        if sizes {
            state.sizes_pending = true;
        }
        if state.running {
            return Queued::Taken;
        }
        let shared = Arc::clone(&self.state);
        let report = Arc::clone(&self.report);
        let runner = Arc::clone(&self.runner);
        let started = start_module("system", true, || {
            thread::Builder::new()
                .name("system".to_owned())
                .spawn(move || run(&shared, &*report, &*runner))
                .map(|_| ())
                .map_err(|error| PlatformError::Failed {
                    context: "the system thread",
                    message: error.to_string(),
                })
        });
        if started.is_some() {
            state.running = true;
            Queued::Taken
        } else {
            // The job and its hold go: it is answered as refused at once.
            state.queue.pop_back();
            if sizes {
                state.sizes_pending = false;
            }
            Queued::Refused
        }
    }

    /// Queues `job`, or answers `action` as failed at once: `Some` is that answer, for a refused path, a full queue or a thread that
    /// cannot start. A worker that is closing answers nothing.
    pub fn submit(&self, job: Option<SystemJob>, action: SystemActionView) -> Option<PortalEvent> {
        let Some(job) = job else {
            tracing::info!(reason = "refused path or no data folder", "system job refused");
            return Some(refused(action));
        };
        match self.queue(job) {
            Queued::Taken | Queued::Closing => None,
            Queued::Refused => Some(refused(action)),
        }
    }

    /// The service closes: the worker ends after its current job and takes no new work. A job that waited and will not run is
    /// answered as failed, so what waits for its answer (a clear that stopped the wallpapers) does not wait for ever.
    pub fn stop(&self) {
        let dropped: Vec<(SystemJob, Option<BusyHold>)> = {
            let mut state = lock(&self.state);
            state.stopping = true;
            let dropped: Vec<(SystemJob, Option<BusyHold>)> = state.queue.drain(..).collect();
            if dropped.iter().any(|(job, _)| job.action().is_none()) {
                state.sizes_pending = false;
            }
            dropped
        };
        for (job, hold) in dropped {
            if let Some(action) = job.action() {
                (self.report)(refused(action).into(), hold);
            }
        }
    }

    /// Whether a job other than the sizes waits, runs, or has an answer the main loop has not handled yet, or a reset waits for the
    /// main loop to apply it: a restore, a reset or a clear asks this first and answers Busy when it is so (SVC-08). The answer
    /// carries the job's hold to the main loop, so a Portal that has the answer is never told Busy for that job, and a request the
    /// loop takes before the answer (a restore not applied yet, a clear whose wallpapers have not started again) still is. The sizes
    /// are read-only and the Portal asks for them all the time, so they never make anything Busy.
    pub fn busy(&self) -> bool {
        self.busy.any()
    }

    /// One more piece of system work that is not done yet and that the main loop applies itself (a reset): the worker counts as
    /// busy until the returned hold is dropped, as for a job whose answer the loop has not handled yet.
    pub fn hold(&self) -> BusyHold {
        self.busy.hold()
    }

    /// Whether a worker thread exists.
    #[cfg(test)]
    fn is_running(&self) -> bool {
        lock(&self.state).running
    }
}

/// Marks the worker as gone when its thread panics outside a job, so the next job starts a new one.
struct PanicMark<'a>(&'a Mutex<State>);

impl Drop for PanicMark<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            lock(self.0).running = false;
        }
    }
}

/// The worker thread: runs the queued jobs and ends, in the locked step that finds the queue empty, after the last one.
fn run(state: &Mutex<State>, report: &Report, runner: &Runner) {
    let _panic_mark = PanicMark(state);
    loop {
        let (job, hold) = {
            let mut guard = lock(state);
            match guard.queue.pop_front() {
                Some(queued) if !guard.stopping => queued,
                _ => {
                    guard.running = false;
                    module_off("system");
                    return;
                }
            }
        };
        let action = job.action();
        // A panic in one job answers failed and does not end the worker or leave the Portal waiting; a sizes job that panics
        // answers nothing, the Portal asks again.
        let answer = catch_unwind(AssertUnwindSafe(|| runner(job)));
        if action.is_none() {
            // The next sizes request starts a new job (it is answered by this one up to here).
            lock(state).sizes_pending = false;
        }
        // The answer carries the job's hold: the job stops being busy when the main loop has handled the answer, not here (a Portal
        // that has the answer must not be told Busy for this job, whenever this thread runs again).
        match (answer, action) {
            (Ok(answer), _) => report(answer, hold),
            (Err(_), Some(action)) => {
                tracing::error!("system job failed, the job panicked");
                report(refused(action).into(), hold);
            }
            (Err(_), None) => tracing::error!("the system sizes job panicked"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        time::{Duration, Instant},
    };

    use super::*;

    /// Waits until `done` holds, for at most ten seconds.
    fn wait(done: impl Fn() -> bool) -> bool {
        let limit = Instant::now() + Duration::from_secs(10);
        while Instant::now() < limit {
            if done() {
                return true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        done()
    }

    /// A report that keeps the answers of the jobs (the restores and resets of the main loop are not answers) and handles each at
    /// once, as the main loop does: the hold it came with is dropped.
    fn collecting(answers: &Arc<Mutex<Vec<PortalEvent>>>) -> Arc<Report> {
        let answers = Arc::clone(answers);
        Arc::new(move |report, _hold| {
            if let SystemReport::Answer(event) = report {
                answers.lock().expect("answers").push(*event);
            }
        })
    }

    fn job(name: &str) -> SystemJob {
        SystemJob::Bundle {
            data_dir: PathBuf::from("data"),
            dest: PathBuf::from(name),
        }
    }

    #[test]
    fn two_jobs_run_one_after_the_other_and_the_worker_ends_when_idle() {
        let answers: Arc<Mutex<Vec<PortalEvent>>> = Arc::default();
        let active = Arc::new(AtomicUsize::new(0));
        let overlapped = Arc::new(AtomicUsize::new(0));
        let report = collecting(&answers);
        let runner = {
            let (active, overlapped) = (Arc::clone(&active), Arc::clone(&overlapped));
            Arc::new(move |job: SystemJob| {
                if active.fetch_add(1, Ordering::SeqCst) != 0 {
                    overlapped.fetch_add(1, Ordering::SeqCst);
                }
                thread::sleep(Duration::from_millis(40));
                active.fetch_sub(1, Ordering::SeqCst);
                let bytes = match &job {
                    SystemJob::Bundle { dest, .. } => dest.to_string_lossy().len() as u64,
                    _ => 0,
                };
                PortalEvent::System(SystemResultView {
                    action: job.action().expect("a job with an action"),
                    outcome: SystemOutcomeView::Done { bytes, path: None },
                })
                .into()
            })
        };
        let worker = SystemWorker::with_runner(report, runner);
        assert!(!worker.is_running(), "no thread exists before a job is queued");

        assert_eq!(worker.queue(job("first")), Queued::Taken);
        assert_eq!(
            worker.queue(SystemJob::ClearLogs {
                log_dir: PathBuf::from("log"),
                keep: Vec::new(),
            }),
            Queued::Taken,
            "a second job waits for its turn"
        );
        assert_eq!(worker.queue(job("third")), Queued::Taken);

        assert!(
            wait(|| answers.lock().expect("answers").len() == 3),
            "all three are answered"
        );
        assert_eq!(overlapped.load(Ordering::SeqCst), 0, "no two jobs ran at the same time");
        let actions: Vec<SystemActionView> = answers
            .lock()
            .expect("answers")
            .iter()
            .map(|event| match event {
                PortalEvent::System(result) => result.action,
                other => panic!("not a System answer: {other:?}"),
            })
            .collect();
        assert_eq!(
            actions,
            [
                SystemActionView::LogBundle,
                SystemActionView::ClearLogs,
                SystemActionView::LogBundle
            ],
            "in the order they were queued"
        );
        assert!(wait(|| !worker.is_running()), "the worker ends after the last job");

        // The next job starts a new thread.
        assert_eq!(worker.queue(job("fourth")), Queued::Taken);
        assert!(wait(|| answers.lock().expect("answers").len() == 4));
        assert!(wait(|| !worker.is_running()));
    }

    /// A sizes job.
    fn sizes() -> SystemJob {
        SystemJob::Sizes {
            log_dir: None,
            cache_dir: None,
            library: None,
            keep: Vec::new(),
        }
    }

    #[test]
    fn a_sizes_request_while_one_is_queued_or_running_is_answered_by_it() {
        let answers: Arc<Mutex<Vec<PortalEvent>>> = Arc::default();
        let report = collecting(&answers);
        let started = Arc::new(AtomicUsize::new(0));
        let release = Arc::new(AtomicUsize::new(0));
        let runner: Arc<Runner> = {
            let (started, release) = (Arc::clone(&started), Arc::clone(&release));
            Arc::new(move |job: SystemJob| {
                started.fetch_add(1, Ordering::SeqCst);
                while release.load(Ordering::SeqCst) == 0 {
                    thread::sleep(Duration::from_millis(2));
                }
                match job.action() {
                    Some(action) => done(action).into(),
                    None => PortalEvent::SystemSizes(sucrose_ipc::portal::SystemSizesView {
                        library_themes: 7,
                        ..Default::default()
                    })
                    .into(),
                }
            })
        };
        let worker = SystemWorker::with_runner(report, runner);

        assert_eq!(worker.queue(sizes()), Queued::Taken);
        assert!(wait(|| started.load(Ordering::SeqCst) == 1), "the first sizes job runs");
        // The Portal asks again while it runs, and once more: the running job answers all of them.
        assert_eq!(worker.queue(sizes()), Queued::Taken);
        assert_eq!(worker.queue(sizes()), Queued::Taken);
        assert!(!worker.busy(), "the sizes never make a restore or a clear Busy");
        assert_eq!(
            worker.queue(SystemJob::ClearStore {
                cache_dir: PathBuf::from("cache"),
            }),
            Queued::Taken
        );
        assert!(worker.busy(), "a clear that waits does");
        release.store(1, Ordering::SeqCst);

        assert!(
            wait(|| answers.lock().expect("answers").len() == 2),
            "one sizes answer and the clear's"
        );
        assert!(wait(|| !worker.is_running()));
        assert_eq!(
            started.load(Ordering::SeqCst),
            2,
            "one sizes job and one clear ran, not three sizes jobs"
        );
        assert!(!worker.busy());
        let sizes_answers = answers
            .lock()
            .expect("answers")
            .iter()
            .filter(|event| matches!(event, PortalEvent::SystemSizes(view) if view.library_themes == 7))
            .count();
        assert_eq!(sizes_answers, 1);

        // Once it ended, the next request measures again.
        assert_eq!(worker.queue(sizes()), Queued::Taken);
        assert!(wait(|| answers.lock().expect("answers").len() == 3));
        assert_eq!(started.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn a_queued_job_that_a_closing_worker_drops_is_answered_as_failed() {
        let answers: Arc<Mutex<Vec<PortalEvent>>> = Arc::default();
        let report = collecting(&answers);
        let gate = Arc::new(AtomicUsize::new(0));
        let runner: Arc<Runner> = {
            let gate = Arc::clone(&gate);
            Arc::new(move |job: SystemJob| {
                while gate.load(Ordering::SeqCst) == 0 {
                    thread::sleep(Duration::from_millis(2));
                }
                done(job.action().expect("a job with an action")).into()
            })
        };
        let worker = SystemWorker::with_runner(report, runner);
        worker.queue(job("running"));
        worker.queue(SystemJob::ClearCache {
            cache_dir: PathBuf::from("cache"),
        });
        assert!(worker.busy());

        worker.stop();

        assert!(
            answers.lock().expect("answers").iter().any(|event| matches!(
                event,
                PortalEvent::System(result) if result.action == SystemActionView::ClearCache
                    && result.outcome == SystemOutcomeView::Failed(SystemFailureView::Other)
            )),
            "the clear that waited is answered, nothing waits for it for ever"
        );
        gate.store(1, Ordering::SeqCst);
        assert!(wait(|| !worker.is_running()));
        assert!(!worker.busy());
    }

    #[test]
    fn a_closing_worker_takes_no_new_job() {
        let worker = SystemWorker::new(Arc::new(|_, _| {}));
        worker.stop();

        assert_eq!(worker.queue(job("late")), Queued::Closing);
        assert!(!worker.is_running());
    }

    #[test]
    fn a_job_that_panics_is_answered_as_failed_and_the_worker_goes_on() {
        let answers: Arc<Mutex<Vec<PortalEvent>>> = Arc::default();
        let report = collecting(&answers);
        let runner: Arc<Runner> = Arc::new(|job: SystemJob| {
            assert!(
                !matches!(&job, SystemJob::Bundle { dest, .. } if dest == Path::new("boom")),
                "the job fails"
            );
            refused(job.action().expect("a job with an action")).into()
        });
        let worker = SystemWorker::with_runner(report, runner);

        worker.queue(job("boom"));
        worker.queue(job("fine"));

        assert!(wait(|| answers.lock().expect("answers").len() == 2));
        assert!(
            answers
                .lock()
                .expect("answers")
                .iter()
                .all(|event| matches!(event, PortalEvent::System(result) if result.outcome == SystemOutcomeView::Failed(SystemFailureView::Other)))
        );
    }

    /// What the service's main loop does with a Restore request (service.rs, `PortalRequest::RestoreSettings`): Busy while a job
    /// counts, else the job is submitted.
    fn restore_request(worker: &SystemWorker, source: &RestoreSourceView) -> Option<PortalEvent> {
        if worker.busy() {
            Some(busy(SystemActionView::Restore))
        } else {
            worker.submit(restore_job(source), SystemActionView::Restore)
        }
    }

    /// The CI failure of portal.rs `system_backup_reset_and_restore_round_trip` without the timing: the report plays the service's
    /// main loop. It handles the answer of a restore that was refused (a missing zip) and takes the Portal's next restore (a relative
    /// folder) at once, while this worker thread is still inside `report` and has run nothing after it. The next restore gets its
    /// own answer, never Busy.
    #[test]
    fn a_portal_that_has_the_answer_is_not_told_busy_for_that_job() {
        let scratch = std::env::temp_dir().join(format!("sucrose-system-{}-answered", std::process::id()));
        let slot: Arc<Mutex<Option<SystemWorker>>> = Arc::default();
        let next: Arc<Mutex<Vec<Option<PortalEvent>>>> = Arc::default();
        let report: Arc<Report> = {
            let (slot, next) = (Arc::clone(&slot), Arc::clone(&next));
            Arc::new(move |report, hold| {
                assert!(
                    matches!(report, SystemReport::Restore(Err(_))),
                    "a missing zip is refused: {report:?}"
                );
                assert!(hold.is_some(), "a restore's answer carries its hold");
                // The main loop has told the Portal: the job's busy state ends with that.
                drop(hold);
                let worker = slot.lock().expect("the slot").clone().expect("the worker");
                let answer = restore_request(&worker, &RestoreSourceView::ClassicFolder("Setting".to_owned()));
                next.lock().expect("the answers").push(answer);
            })
        };
        let worker = SystemWorker::new(report);
        *slot.lock().expect("the slot") = Some(worker.clone());

        let restore = SystemJob::Restore {
            data_dir: scratch.clone(),
            source: RestoreSource::Zip(scratch.join("missing.zip")),
        };
        assert_eq!(worker.queue(restore), Queued::Taken);

        assert!(wait(|| !next.lock().expect("the answers").is_empty()));
        assert_eq!(
            *next.lock().expect("the answers"),
            [Some(refused(SystemActionView::Restore))],
            "the next restore is refused for its own path, not Busy"
        );
        assert!(wait(|| !worker.is_running()));
        assert!(!worker.busy());
        slot.lock().expect("the slot").take();
    }

    /// The answers a test keeps unhandled: whether each was a sizes answer, and the hold it came with.
    type Kept = Arc<Mutex<Vec<(bool, Option<BusyHold>)>>>;

    /// A request the main loop takes before it has handled a job's answer is still Busy: a restore it read is not applied yet, the
    /// wallpapers a clear stopped have not started again. The job counts from the moment it is queued, also after the worker thread
    /// has ended, until the hold its answer carries is dropped. A sizes answer carries none.
    #[test]
    fn a_job_is_busy_until_the_main_loop_has_handled_its_answer() {
        let kept: Kept = Arc::default();
        let report: Arc<Report> = {
            let kept = Arc::clone(&kept);
            Arc::new(move |report, hold| {
                let sizes =
                    matches!(&report, SystemReport::Answer(event) if matches!(**event, PortalEvent::SystemSizes(_)));
                kept.lock().expect("the holds").push((sizes, hold));
            })
        };
        let runner: Arc<Runner> = Arc::new(|job: SystemJob| match job.action() {
            Some(action) => done(action).into(),
            None => PortalEvent::SystemSizes(sucrose_ipc::portal::SystemSizesView::default()).into(),
        });
        let worker = SystemWorker::with_runner(report, runner);
        assert!(!worker.busy());

        assert_eq!(
            worker.queue(SystemJob::ClearStore {
                cache_dir: PathBuf::from("cache"),
            }),
            Queued::Taken
        );
        assert!(worker.busy(), "busy from the moment it is queued");
        assert!(
            wait(|| kept.lock().expect("the holds").len() == 1 && !worker.is_running()),
            "the job was answered and the worker thread ended"
        );
        assert!(worker.busy(), "the main loop has not handled the answer yet");
        let (_, hold) = kept.lock().expect("the holds").pop().expect("the answer");
        assert!(hold.is_some(), "the answer carries the job's hold");
        drop(hold);
        assert!(!worker.busy(), "handled: the job no longer counts");

        assert_eq!(worker.queue(sizes()), Queued::Taken);
        assert!(wait(|| kept.lock().expect("the holds").len() == 1));
        let (sizes_answer, hold) = kept.lock().expect("the holds").pop().expect("the sizes answer");
        assert!(sizes_answer && hold.is_none(), "the sizes never hold anything");
        assert!(!worker.busy());
    }

    #[test]
    fn a_destination_must_be_an_absolute_path_of_reasonable_length() {
        let absolute = std::env::temp_dir().join("bundle.zip");

        assert_eq!(
            accepted_destination(&absolute.to_string_lossy()),
            Some(absolute.clone())
        );
        assert_eq!(accepted_destination(""), None);
        assert_eq!(accepted_destination("bundle.zip"), None, "a relative path is refused");
        assert_eq!(accepted_destination("..\\bundle.zip"), None);
        let long = format!("{}{}", absolute.to_string_lossy(), "x".repeat(MAX_PATH_TEXT));
        assert_eq!(
            accepted_destination(&long),
            None,
            "a path past MAX_PATH_TEXT is refused"
        );
    }

    #[test]
    fn a_bundle_job_writes_the_zip_and_answers_with_its_size_and_path() {
        let scratch = std::env::temp_dir().join(format!("sucrose-system-{}-bundle", std::process::id()));
        let _ = std::fs::remove_dir_all(&scratch);
        std::fs::create_dir_all(scratch.join("Setting")).expect("a folder");
        std::fs::write(scratch.join("Setting").join("Sucrose.json"), b"{}").expect("a file");
        let dest = scratch.join("out.zip");

        let SystemReport::Answer(answer) = execute(SystemJob::Bundle {
            data_dir: scratch.clone(),
            dest: dest.clone(),
        }) else {
            panic!("a bundle is answered");
        };

        let size = std::fs::metadata(&dest).expect("the zip exists").len();
        assert_eq!(
            *answer,
            PortalEvent::System(SystemResultView {
                action: SystemActionView::LogBundle,
                outcome: SystemOutcomeView::Done {
                    bytes: size,
                    path: Some(dest.to_string_lossy().into_owned()),
                },
            })
        );
        let _ = std::fs::remove_dir_all(&scratch);
    }
}
