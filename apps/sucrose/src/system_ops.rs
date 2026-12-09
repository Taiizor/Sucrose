//! The system worker (SVC-07, Round D): a thread that exists only while a System job is queued or running and ends after the last
//! one (D-008, module name `system`). Its jobs run one after the other in the order they were queued; each is answered with a
//! [`PortalEvent::System`]. The jobs are the log bundle, Clear Logs, the settings backup and the reading of a restore (SVC-08: the worker
//! only reads and checks the backup, the service's main loop applies it); the later plans of Round D queue their System page actions
//! (the cache and library clears) here too.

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
    logs::{self, BundleFailure, BundleOutcome},
    modules::{module_off, start_module},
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
    /// A reset the main loop asked itself to apply, so a reset and a restore end in the same place.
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
}

impl SystemJob {
    /// The action this job answers as.
    #[must_use]
    pub const fn action(&self) -> SystemActionView {
        match self {
            Self::Bundle { .. } => SystemActionView::LogBundle,
            Self::ClearLogs { .. } => SystemActionView::ClearLogs,
            Self::Backup { .. } => SystemActionView::Backup,
            Self::Restore { .. } => SystemActionView::Restore,
        }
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

/// The answer to a job that was refused before it was queued (a bad destination).
#[must_use]
pub fn refused(action: SystemActionView) -> PortalEvent {
    PortalEvent::System(SystemResultView {
        action,
        outcome: SystemOutcomeView::Failed(SystemFailureView::Other),
    })
}

/// Runs one job on the calling thread and answers it.
fn execute(job: SystemJob) -> SystemReport {
    let action = job.action();
    let outcome = match job {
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

/// Where the worker's answers go (the service's main thread).
type Report = dyn Fn(SystemReport) + Send + Sync;

/// How the worker runs one job.
type Runner = dyn Fn(SystemJob) -> SystemReport + Send + Sync;

struct State {
    /// Whether a worker thread exists.
    running: bool,
    /// Whether the service is closing: the worker ends after its current job and drops the rest.
    stopping: bool,
    /// The jobs that wait for their turn, oldest first.
    queue: VecDeque<SystemJob>,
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
}

impl SystemWorker {
    /// A worker that sends every answer to `report`. No thread exists yet.
    pub fn new(report: Arc<Report>) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                running: false,
                stopping: false,
                queue: VecDeque::new(),
            })),
            report,
            runner: Arc::new(execute),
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

    /// Queues `job`; the thread starts when none runs. Jobs run in the order they were queued, one at a time.
    pub fn queue(&self, job: SystemJob) -> Queued {
        let mut state = lock(&self.state);
        if state.stopping {
            return Queued::Closing;
        }
        if state.queue.len() >= MAX_QUEUED {
            tracing::warn!("system job refused, the queue is full");
            return Queued::Refused;
        }
        state.queue.push_back(job);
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
            state.queue.pop_back();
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

    /// The service closes: the worker ends after its current job and takes no new work.
    pub fn stop(&self) {
        let mut state = lock(&self.state);
        state.stopping = true;
        state.queue.clear();
    }

    /// Whether a job runs or waits: a restore or a reset asks this first and answers Busy when it is so (SVC-08).
    pub fn busy(&self) -> bool {
        let state = lock(&self.state);
        state.running || !state.queue.is_empty()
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
        let job = {
            let mut guard = lock(state);
            match guard.queue.pop_front() {
                Some(job) if !guard.stopping => job,
                _ => {
                    guard.running = false;
                    module_off("system");
                    return;
                }
            }
        };
        let action = job.action();
        // A panic in one job answers failed and does not end the worker or leave the Portal waiting.
        let answer = catch_unwind(AssertUnwindSafe(|| runner(job))).unwrap_or_else(|_| {
            tracing::error!("system job failed, the job panicked");
            refused(action).into()
        });
        report(answer);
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

    /// A report that keeps the answers of the jobs (the restores and resets of the main loop are not answers).
    fn collecting(answers: &Arc<Mutex<Vec<PortalEvent>>>) -> Arc<Report> {
        let answers = Arc::clone(answers);
        Arc::new(move |report| {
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
                    action: job.action(),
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

    #[test]
    fn a_closing_worker_takes_no_new_job() {
        let worker = SystemWorker::new(Arc::new(|_| {}));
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
            refused(job.action()).into()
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
