//! The theme worker of the service (Round C, THEM-03, D-27): everything that changes a theme of the library on disk runs
//! here, in the service, which is the only writer of the library (D-032); the Portal reads the library and sends requests.
//! Round C adds create, import, edit, export and publish to the jobs of this worker; the delete (05-39) and the import
//! (05-40) are in.
//!
//! The worker is an optional module (D-008): no thread exists while no job is queued. The first job starts the thread (log
//! `theme worker started`), the thread ends [`IDLE_END`] after its queue empties (log `theme worker stopped`) and the
//! next job starts a new one. Jobs run one at a time, in the order they arrived; the recycle bin is reached through COM on
//! Windows, so it is only ever called from this thread, never from the service's main loop.
//!
//! A delete moves the theme's folder to the recycle bin or trash (never `remove_dir_all`, D-27) and then deletes the theme's
//! property files for good: the cache file `<Cache/Properties>/<folder>.json` and every working copy of the theme under
//! `<data_dir>/Properties`. What the Portal names is one folder name and nothing else: [`is_library_folder`] decides whether it
//! is one, and a link is never followed or moved.

use std::{
    collections::VecDeque,
    fs,
    io::{self, Read as _, Write as _},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Component, Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use sucrose_core::{
    archive::{CompatibilityType, ExtractCaps, ExtractError, compress_theme, extract_theme, validate_archive},
    author::{
        COVER_EXTENSIONS, FieldError, PREMIUM_FILE, PREVIEW_EXTENSIONS, ThemeFields, file_name_for, has_extension,
        increment_version, known_language_code, validate_fields, validate_localization, validate_texts,
    },
    guard::{GuardError, GuardLimits, GuardOutcome, KnownFolders, scan_folder},
    library::{check_theme, is_staging, scan},
    store_marker::STORE_MARKER,
    theme::{INFO_FILE, SucroseInfo, ThemeError, WallpaperType, read_info, write_info},
    version::{LegacyVersion, app_version},
};
use sucrose_http::{
    Client, ErrorKind, HttpError, Progress,
    soferity::{self, DownloadPostError, UPLOAD_MAX_BYTES, UploadError},
};
use sucrose_ipc::portal::{
    CreateFailure, CreateStageView, CreateThemeView, DeleteOutcome, ExportOutcome, ImportOutcome, MAX_PATH_TEXT,
    PortalEvent, PublishStageView, SaveOutcome, ThemeEditView,
};
use sucrose_platform::Thumbnail;
use sucrose_store::{SOFERITY, install::install_key};

use crate::{
    busy::{BusyCount, BusyHold},
    library_ops::{Trash, copy_tree_cancellable},
    service::properties::{PropertiesKind, copy_path},
    theme_preview::{self, PreviewError, PreviewOutcome},
};

/// The extension a Gif theme's source file has (any letter case).
const GIF_EXTENSIONS: [&str; 1] = ["gif"];

/// The extensions a Video theme's source file has (any letter case): the legacy picker filter of the create dialog.
const VIDEO_EXTENSIONS: [&str; 13] = [
    "mp4", "avi", "mov", "mkv", "ogv", "flv", "wmv", "hevc", "webm", "mpeg", "mpeg1", "mpeg2", "mpeg4",
];

/// The extensions a Web theme's source file has (any letter case): the pages the legacy picker took (HTM, XML, HTML, SHTML and
/// XHTML). The theme copies the whole folder of the file.
const WEB_EXTENSIONS: [&str; 5] = ["htm", "xml", "html", "shtml", "xhtml"];

/// The extensions an Application theme's source file has (any letter case): the legacy picker took EXE; an MSI is accepted as the
/// legacy dialog's code did, while the Use gate of Phase 4 starts only an EXE. The theme copies the whole folder of the file and
/// never starts it.
const APPLICATION_EXTENSIONS: [&str; 2] = ["exe", "msi"];

/// How long the worker waits with an empty queue before it ends.
pub const IDLE_END: Duration = Duration::from_secs(30);

/// The most jobs that wait; a job beyond that is answered as failed at once.
const MAX_QUEUED: usize = 64;

/// The longest folder name the worker accepts, in bytes (the limit of a file name).
const MAX_FOLDER_NAME: usize = 255;

/// The cover a created theme gets when none is picked: the legacy `Thumbnail.jpg` of the C# create dialog.
const DEFAULT_COVER: &[u8] = include_bytes!("../assets/theme/Thumbnail.jpg");

/// The file name of [`DEFAULT_COVER`] inside the theme.
const DEFAULT_COVER_NAME: &str = "Thumbnail.jpg";

/// The preview a created theme gets when none is picked (D-26, "other types"): the legacy `Preview.gif`.
pub(crate) const DEFAULT_PREVIEW: &[u8] = include_bytes!("../assets/theme/Preview.gif");

/// The cover a Gif or Video theme gets when none is picked and the shell has no thumbnail of its source: the legacy
/// `Default.jpg` of the Portal (its `ThumbnailLoader` fell back to it), written into the theme as `Thumbnail.jpg`.
const DEFAULT_SHELL_COVER: &[u8] = include_bytes!("../assets/theme/Default.jpg");

/// The size the shell is asked for a thumbnail at (the legacy dialog took the extra large bitmap).
const SHELL_COVER_SIDE: u32 = 1024;

/// The file name of [`DEFAULT_PREVIEW`] inside the theme.
const DEFAULT_PREVIEW_NAME: &str = "Preview.gif";

/// The empty file a create puts into its staging folder while it works, so that the next create can tell what a dead
/// create left behind from a staging folder of the store or of an import (the create removes it before the rename).
pub(crate) const CREATE_MARKER: &str = ".creating";

/// Where a job finds and changes things; read from the settings when the request was accepted, so a library move that
/// happens later does not change where a queued job works.
#[derive(Debug, Clone)]
pub struct ThemeDirs {
    /// The library folder.
    pub library: PathBuf,
    /// The folder with the per-theme property caches (`Cache/Properties`).
    pub properties_cache: Option<PathBuf>,
    /// The folder with the working copies of the property files (`<data_dir>/Properties`).
    pub properties: Option<PathBuf>,
}

/// One piece of work for the worker.
enum ThemeJob {
    /// Move the theme `folder` to the bin and delete its property files.
    Delete { folder: String, dirs: ThemeDirs },
    /// Import the theme archives at `paths` into `library`, one after the other.
    Import { paths: Vec<String>, library: PathBuf },
    /// Create the theme `view` describes in `library`.
    Create {
        view: Box<CreateThemeView>,
        library: PathBuf,
        /// Set by [`ThemeWorker::cancel_create`]: Stop Creating.
        cancel: Arc<AtomicBool>,
    },
    /// Save the edited texts of the theme `folder` of `library`.
    Save {
        folder: String,
        edit: Box<ThemeEditView>,
        library: PathBuf,
    },
    /// Write the theme `folder` of `library` as the archive `destination`.
    Export {
        folder: String,
        destination: String,
        library: PathBuf,
    },
    /// Publish the theme `folder` of `library` in the store category `category`.
    Publish {
        folder: String,
        category: String,
        library: PathBuf,
        /// `General.UserAgent`, read when the request was accepted.
        user_agent: String,
        /// `General.InstallationId`, read when the request was accepted (D-43). A publish is the person's own action, so the
        /// consent answer does not gate it (D-42).
        identity: String,
        /// Set by [`ThemeWorker::cancel_publish`]: Stop Upload.
        cancel: Arc<AtomicBool>,
    },
}

/// Where the worker's answers go (the service sends them to the Portal). A job's last answer comes with the job's hold: the worker
/// counts as busy until the service has handled that answer ([`crate::busy`]); the answers before it come with none.
type Report = dyn Fn(PortalEvent, Option<BusyHold>) + Send + Sync;

/// How the worker asks the OS shell for the thumbnail of a file: `None` when the OS cannot or the shell has none.
type Shell = dyn Fn(&Path) -> Option<Thumbnail> + Send + Sync;

/// The OS shell's thumbnail of `path` (`Platform::shell_thumbnail`), asked on the worker's own thread.
fn os_shell(path: &Path) -> Option<Thumbnail> {
    let platform = sucrose_platform::current();
    if !platform.capabilities().shell_thumbnail {
        return None;
    }
    platform
        .shell_thumbnail(path, SHELL_COVER_SIDE)
        .inspect_err(|error| tracing::info!(%error, "the shell has no thumbnail for a created theme's file"))
        .ok()
}

/// The recycle bin as the worker uses it.
type Bin = dyn Trash + Send + Sync;

struct State {
    /// Whether a worker thread exists.
    running: bool,
    /// Whether the service is closing: the worker ends after its current job and drops the rest.
    stopping: bool,
    /// The jobs that wait for their turn, oldest first.
    queue: VecDeque<ThemeJob>,
    /// The cancel flag of the create that runs now; none while no create runs, so a cancel that arrives late does nothing.
    running_create: Option<Arc<AtomicBool>>,
    /// The cancel flag of the publish that waits or runs; none while there is none, so a second publish is refused and a cancel
    /// that arrives late does nothing. It goes before the publish's last stage is sent, so a Portal that has heard the end can
    /// publish again at once.
    publishing: Option<Arc<AtomicBool>>,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    /// The jobs taken from the queue whose last answer the service has not handled yet: the thread that waits for the next job
    /// is idle. A job's hold is taken in the locked step that takes it from the queue.
    busy: BusyCount,
}

fn lock(shared: &Shared) -> MutexGuard<'_, State> {
    shared.state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What [`ThemeWorker::queue`] did with a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Queued {
    /// The job waits for its turn (or runs).
    Taken,
    /// The queue is full or the thread cannot start.
    Refused,
    /// The worker is closing and takes no new work.
    Closing,
}

/// The theme worker as the service holds it: jobs go in, the thread starts when there is work and ends when it is idle.
pub struct ThemeWorker {
    shared: Arc<Shared>,
    trash: Arc<Bin>,
    report: Arc<Report>,
    shell: Arc<Shell>,
    publisher: Arc<Publisher>,
    idle: Duration,
}

impl ThemeWorker {
    /// A worker that moves folders to `trash` and sends every answer to `report`. No thread exists yet.
    pub fn new(trash: Arc<Bin>, report: Arc<Report>) -> Self {
        Self::with_idle(trash, report, IDLE_END)
    }

    fn with_idle(trash: Arc<Bin>, report: Arc<Report>, idle: Duration) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    running: false,
                    stopping: false,
                    queue: VecDeque::new(),
                    running_create: None,
                    publishing: None,
                }),
                wake: Condvar::new(),
                busy: BusyCount::default(),
            }),
            trash,
            report,
            shell: Arc::new(os_shell),
            publisher: Arc::new(Publisher {
                uploader: Box::new(|user_agent: &str, identity: &str| {
                    Box::new(SystemUploader::new(user_agent, identity)) as Box<dyn Uploader>
                }),
                temp: std::env::temp_dir(),
            }),
            idle,
        }
    }

    /// The same worker with another way to reach the store server and another folder for the temporary archive (tests).
    #[cfg(test)]
    fn with_publisher(mut self, uploader: Box<UploaderFactory>, temp: PathBuf) -> Self {
        self.publisher = Arc::new(Publisher { uploader, temp });
        self
    }

    /// Queues the delete of the theme `folder`; the answer is a [`PortalEvent::ThemeDeleted`]. The caller has checked the
    /// name and that the theme does not play; [`delete`] checks the name again. A full queue or a thread that cannot start
    /// answers [`DeleteOutcome::Failed`] at once; a worker that is closing answers nothing.
    pub fn delete(&self, folder: String, dirs: ThemeDirs) {
        let job = ThemeJob::Delete {
            folder: folder.clone(),
            dirs,
        };
        if self.queue(job) == Queued::Refused {
            tracing::warn!(%folder, "theme delete failed, the theme worker cannot take it");
            (self.report)(
                PortalEvent::ThemeDeleted {
                    folder,
                    outcome: DeleteOutcome::Failed,
                },
                None,
            );
        }
    }

    /// Queues the import of the archives at `paths` (absolute paths, at most [`MAX_IMPORT_FILES`] of them: the caller cuts
    /// the list) into `library`; the answers are [`PortalEvent::ImportRow`]s and one [`PortalEvent::ImportDone`]. One import
    /// runs at a time: a second request waits behind the first. A full queue or a thread that cannot start answers every
    /// file as a location error at once; a worker that is closing answers nothing.
    pub fn import(&self, paths: Vec<String>, library: PathBuf) {
        let rejected = paths.clone();
        if self.queue(ThemeJob::Import { paths, library }) == Queued::Refused {
            tracing::warn!("theme import failed, the theme worker cannot take it");
            for event in import_unavailable(&rejected) {
                (self.report)(event, None);
            }
        }
    }

    /// Queues the creation of the theme `view` describes in `library`; the answers are [`PortalEvent::CreateProgress`]. One
    /// create runs at a time, behind every job queued before it. A full queue or a thread that cannot start answers
    /// [`CreateFailure::Library`] at once; a worker that is closing answers nothing.
    pub fn create(&self, view: CreateThemeView, library: PathBuf) {
        let job = ThemeJob::Create {
            view: Box::new(view),
            library,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        if self.queue(job) == Queued::Refused {
            tracing::warn!(reason = "the theme worker cannot take it", "theme create failed");
            (self.report)(
                PortalEvent::CreateProgress(CreateStageView::Failed(CreateFailure::Library)),
                None,
            );
        }
    }

    /// Queues the save of the edited texts of the theme `folder` of `library`; the answer is a [`PortalEvent::ThemeSaved`]. The
    /// caller has checked the name; [`save`] checks it again. A full queue or a thread that cannot start answers
    /// [`SaveOutcome::Failed`] at once; a worker that is closing answers nothing.
    pub fn save(&self, folder: String, edit: ThemeEditView, library: PathBuf) {
        let job = ThemeJob::Save {
            folder: folder.clone(),
            edit: Box::new(edit),
            library,
        };
        if self.queue(job) == Queued::Refused {
            tracing::warn!(%folder, "theme save failed, the theme worker cannot take it");
            (self.report)(
                PortalEvent::ThemeSaved {
                    folder,
                    outcome: SaveOutcome::Failed,
                },
                None,
            );
        }
    }

    /// Queues the export of the theme `folder` of `library` as the archive `destination` (an absolute path the person chose); the
    /// answer is a [`PortalEvent::ExportResult`]. The caller has checked the name; [`export`] checks everything again. A full queue
    /// or a thread that cannot start answers [`ExportOutcome::Failed`] at once; a worker that is closing answers nothing.
    pub fn export(&self, folder: String, destination: String, library: PathBuf) {
        let job = ThemeJob::Export {
            folder: folder.clone(),
            destination,
            library,
        };
        if self.queue(job) == Queued::Refused {
            tracing::warn!(%folder, "theme export failed, the theme worker cannot take it");
            (self.report)(
                PortalEvent::ExportResult {
                    folder,
                    outcome: ExportOutcome::Failed,
                },
                None,
            );
        }
    }

    /// Queues the publish of the theme `folder` of `library` in the store category `category` ([`publish`]); the answers are
    /// [`PortalEvent::Publish`]. `user_agent` is `General.UserAgent` and `identity` the installation ID, both read when the request is accepted. One publish runs at a time: a request while one waits or runs is
    /// refused and logged, and answers nothing (the stages on their way belong to the first one). A full queue or a thread that
    /// cannot start answers [`PublishStageView::Failed`] at once; a worker that is closing answers nothing.
    pub fn publish(&self, folder: String, category: String, library: PathBuf, user_agent: String, identity: String) {
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut state = lock(&self.shared);
            if state.stopping {
                return;
            }
            if state.publishing.is_some() {
                tracing::warn!("theme publish refused, one is already queued or running");
                return;
            }
            state.publishing = Some(Arc::clone(&cancel));
        }
        let job = ThemeJob::Publish {
            folder,
            category,
            library,
            user_agent,
            identity,
            cancel,
        };
        match self.queue(job) {
            Queued::Taken => {}
            Queued::Refused => {
                lock(&self.shared).publishing = None;
                tracing::warn!("theme publish failed, the theme worker cannot take it");
                (self.report)(PortalEvent::Publish(PublishStageView::Failed { status: None }), None);
            }
            Queued::Closing => lock(&self.shared).publishing = None,
        }
    }

    /// Stop Upload: the publish that runs or waits stops at its next check and answers [`PublishStageView::Cancelled`]; inside the
    /// upload the next chunk is not sent. A publish that already ended is not affected.
    pub fn cancel_publish(&self) {
        if let Some(cancel) = &lock(&self.shared).publishing {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Stop Creating: the create that runs and every create that waits stop at their next check and answer
    /// [`CreateStageView::Cancelled`]. A create that already finished is not affected.
    pub fn cancel_create(&self) {
        let state = lock(&self.shared);
        for job in &state.queue {
            if let ThemeJob::Create { cancel, .. } = job {
                cancel.store(true, Ordering::Relaxed);
            }
        }
        if let Some(cancel) = &state.running_create {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Puts `job` in the queue and wakes the thread, starting it when none runs.
    fn queue(&self, job: ThemeJob) -> Queued {
        let queued = {
            let mut state = lock(&self.shared);
            if state.stopping {
                return Queued::Closing;
            }
            if state.queue.len() >= MAX_QUEUED {
                Queued::Refused
            } else {
                state.queue.push_back(job);
                if self.ensure_running(&mut state) {
                    Queued::Taken
                } else {
                    state.queue.pop_back();
                    Queued::Refused
                }
            }
        };
        if queued == Queued::Taken {
            self.shared.wake.notify_all();
        }
        queued
    }

    /// The service closes: the worker ends after its current job and takes no new work.
    pub fn stop(&self) {
        {
            let mut state = lock(&self.shared);
            state.stopping = true;
            state.queue.clear();
            // A publish that runs ends at its next check and deletes its temporary archive.
            if let Some(cancel) = state.publishing.take() {
                cancel.store(true, Ordering::Relaxed);
            }
        }
        self.shared.wake.notify_all();
    }

    /// Whether a job waits, runs, or has a last answer the service has not handled yet: a clear of the library, the cache or the
    /// store cache answers Busy while it is so (SVC-08). The answer carries the job's hold to the service's main loop, so a Portal
    /// that has the answer is never told Busy for that job, and a clear the loop takes before the answer (a created theme's Auto
    /// Start not run yet) still is. The idle thread that waits for the next job does not count.
    pub fn busy(&self) -> bool {
        let state = lock(&self.shared);
        self.shared.busy.any() || !state.queue.is_empty()
    }

    /// A probe of [`ThemeWorker::busy`] for another worker: the store worker asks it before it clears leftover staging
    /// folders of the library, because an import or a create that runs stages in folders named like those leftovers (WR-02).
    pub fn busy_probe(&self) -> Arc<dyn Fn() -> bool + Send + Sync> {
        let shared = Arc::clone(&self.shared);
        Arc::new(move || shared.busy.any() || !lock(&shared).queue.is_empty())
    }

    /// Whether a worker thread exists.
    #[cfg(test)]
    fn is_running(&self) -> bool {
        lock(&self.shared).running
    }

    /// Starts the worker thread when none runs; `false` when it cannot start.
    fn ensure_running(&self, state: &mut State) -> bool {
        if state.running {
            return true;
        }
        let shared = Arc::clone(&self.shared);
        let trash = Arc::clone(&self.trash);
        let report = Arc::clone(&self.report);
        let shell = Arc::clone(&self.shell);
        let publisher = Arc::clone(&self.publisher);
        let idle = self.idle;
        let spawned = thread::Builder::new()
            .name("theme".to_owned())
            .spawn(move || run(&shared, &*trash, &*report, &*shell, &publisher, idle));
        match spawned {
            Ok(_) => {
                state.running = true;
                true
            }
            Err(error) => {
                tracing::warn!(%error, "cannot start the theme thread");
                false
            }
        }
    }
}

/// Marks the worker as gone when its thread panics, so the next job starts a new one (the job's hold goes as the stack unwinds).
/// A normal end marks it itself, in the locked step that decides to end (a new worker may already run by the time this thread
/// has finished).
struct PanicMark<'a>(&'a Shared);

impl Drop for PanicMark<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            lock(self.0).running = false;
        }
    }
}

/// Waits for the next job and takes its hold in the locked step that takes it from the queue, so [`ThemeWorker::busy`] always sees
/// it in one of the two places; ends (and marks the worker as gone, in the same locked step) after `idle` without one.
fn next_job(shared: &Shared, idle: Duration) -> Option<(ThemeJob, BusyHold)> {
    let mut state = lock(shared);
    let mut deadline = None;
    loop {
        if state.stopping {
            state.running = false;
            return None;
        }
        if let Some(job) = state.queue.pop_front() {
            if let ThemeJob::Create { cancel, .. } = &job {
                state.running_create = Some(Arc::clone(cancel));
            }
            return Some((job, shared.busy.hold()));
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

/// The worker thread. Each job sends its last answer with the job's hold, after everything the job changes in the worker's state
/// (the publish and create flags): the service drops the hold once it has handled that answer, so the job is busy until then and
/// not a moment longer (SVC-08). The answers before the last one come with no hold.
fn run(shared: &Shared, trash: &Bin, report: &Report, shell: &Shell, publisher: &Publisher, idle: Duration) {
    let _panic_mark = PanicMark(shared);
    tracing::info!("theme worker started");
    let progress = |event: PortalEvent| report(event, None);
    while let Some((job, hold)) = next_job(shared, idle) {
        match job {
            ThemeJob::Delete { folder, dirs } => {
                // A panic in one delete answers failed and does not end the worker or leave the Portal waiting.
                let outcome = catch_unwind(AssertUnwindSafe(|| delete(&folder, &dirs, trash))).unwrap_or_else(|_| {
                    tracing::error!(%folder, "theme delete failed, the delete panicked");
                    DeleteOutcome::Failed
                });
                report(PortalEvent::ThemeDeleted { folder, outcome }, Some(hold));
            }
            ThemeJob::Save { folder, edit, library } => {
                // A panic in one save answers failed and does not end the worker or leave the dialog waiting.
                let outcome = catch_unwind(AssertUnwindSafe(|| save(&folder, &edit, &library))).unwrap_or_else(|_| {
                    tracing::error!(%folder, "theme save failed, the save panicked");
                    SaveOutcome::Failed
                });
                report(PortalEvent::ThemeSaved { folder, outcome }, Some(hold));
            }
            ThemeJob::Export {
                folder,
                destination,
                library,
            } => {
                // A panic in one export answers failed and does not end the worker or leave the dialog waiting.
                let outcome = catch_unwind(AssertUnwindSafe(|| export(&folder, &destination, &library)))
                    .unwrap_or_else(|_| {
                        tracing::error!(%folder, "theme export failed, the export panicked");
                        ExportOutcome::Failed
                    });
                report(PortalEvent::ExportResult { folder, outcome }, Some(hold));
            }
            ThemeJob::Publish {
                folder,
                category,
                library,
                user_agent,
                identity,
                cancel,
            } => {
                let uploader = (publisher.uploader)(&user_agent, &identity);
                let say = |stage: PublishStageView| progress(PortalEvent::Publish(stage));
                // A panic in one publish answers failed and does not end the worker or leave the dialog waiting; the temporary
                // archive is deleted while the stack unwinds.
                let end = catch_unwind(AssertUnwindSafe(|| {
                    publish(&folder, &category, &library, &publisher.temp, &*uploader, &cancel, &say)
                }))
                .unwrap_or_else(|_| {
                    tracing::error!("theme publish failed, the publish panicked");
                    PublishStageView::Failed { status: None }
                });
                // The next publish is taken before the dialog hears how this one ended.
                lock(shared).publishing = None;
                report(PortalEvent::Publish(end), Some(hold));
            }
            ThemeJob::Import { paths, library } => {
                let stopping = || lock(shared).stopping;
                // A run the closing service stopped has no summary; its hold goes with the job.
                if let Some(done) = import_files(&paths, &library, &progress, &stopping, &ExtractCaps::DEFAULT) {
                    report(done, Some(hold));
                }
            }
            ThemeJob::Create { view, library, cancel } => {
                let stopping = || lock(shared).stopping;
                // Only a theme that copies a folder asks the OS for its known folders.
                let known = if matches!(view.kind, WallpaperType::Web | WallpaperType::Application) {
                    sucrose_platform::current().known_folders()
                } else {
                    KnownFolders::default()
                };
                let end = create_files(&view, &library, &progress, &stopping, shell, &known, &cancel);
                lock(shared).running_create = None;
                report(end, Some(hold));
            }
        }
    }
    tracing::info!("theme worker stopped");
}

/// Whether `name` is one plain folder name that can name a theme of the library: not empty, no separator, drive or stream
/// mark, not `.` or `..`, no trailing dot or space (Windows drops them, so `x.tmp.` would name the staging folder `x.tmp`), and
/// not a staging folder (`.tmp`).
#[must_use]
pub fn is_library_folder(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!((parts.next(), parts.next()), (Some(Component::Normal(_)), None))
        && !name.contains(['/', '\\', ':', '\0'])
        && !name.ends_with(['.', ' '])
        && name.len() <= MAX_FOLDER_NAME
        && !is_staging(name)
}

/// Deletes the theme `folder` of the library: the folder goes to the bin, then the theme's property files are deleted for
/// good. A name that is not one library folder, a folder that is not there, a link and anything that is not a folder
/// touch nothing and answer [`DeleteOutcome::Missing`]; a bin that refuses the folder leaves everything where it is and
/// answers [`DeleteOutcome::Failed`]. The caller decides whether the theme plays.
pub fn delete(folder: &str, dirs: &ThemeDirs, trash: &dyn Trash) -> DeleteOutcome {
    if !is_library_folder(folder) {
        tracing::info!(%folder, reason = "not a library folder", "theme delete refused");
        return DeleteOutcome::Missing;
    }
    let target = dirs.library.join(folder);
    match target.symlink_metadata() {
        Ok(meta) if meta.file_type().is_symlink() => {
            tracing::info!(%folder, reason = "a link", "theme delete refused");
            return DeleteOutcome::Missing;
        }
        Ok(meta) if !meta.is_dir() => {
            tracing::info!(%folder, reason = "not a folder", "theme delete refused");
            return DeleteOutcome::Missing;
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            tracing::info!(%folder, reason = "gone", "theme delete refused");
            return DeleteOutcome::Missing;
        }
        Err(error) => {
            tracing::warn!(%folder, %error, "theme delete failed, the folder cannot be read");
            return DeleteOutcome::Failed;
        }
    }
    if let Err(error) = trash.move_to_trash(&target) {
        tracing::warn!(%folder, %error, "theme delete failed, the bin refused the folder");
        return DeleteOutcome::Failed;
    }
    delete_property_files(folder, dirs);
    tracing::info!(%folder, "theme deleted");
    DeleteOutcome::Deleted
}

/// The suffix of the file a save writes before it renames it over `SucroseInfo.json`.
const SAVE_SUFFIX: &str = ".part";

/// Saves what the Edit Theme dialog holds into the theme `folder` of `library` (THEM-02): the title, description, author,
/// contact, tags (empty is `null`, as the legacy edit writes it), the arguments of an Application (empty is `null`) and the
/// localization (`null` when no language is left) replace the file's own, `Version` goes up by the legacy step, and every
/// other field, unknown ones included, stays as it was. The file is written next to the original and renamed over it, so a
/// crash leaves the old file or the new one, never half of one. A name that is not one library folder, a link, a folder that is
/// gone or without a description touch nothing and answer [`SaveOutcome::Missing`]; a field the legacy rules refuse answers
/// [`SaveOutcome::Invalid`] before anything is read from the disk but the folder's state. The caller decides nothing else: a
/// theme that plays is saved too, and nothing restarts it.
pub fn save(folder: &str, edit: &ThemeEditView, library: &Path) -> SaveOutcome {
    if !is_library_folder(folder) {
        tracing::info!(%folder, reason = "not a library folder", "theme save refused");
        return SaveOutcome::Missing;
    }
    let dir = library.join(folder);
    match dir.symlink_metadata() {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
        Ok(_) => {
            tracing::info!(%folder, reason = "not a plain folder", "theme save refused");
            return SaveOutcome::Missing;
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            tracing::info!(%folder, reason = "gone", "theme save refused");
            return SaveOutcome::Missing;
        }
        Err(error) => {
            tracing::warn!(%folder, %error, "theme save failed, the folder cannot be read");
            return SaveOutcome::Failed;
        }
    }
    let mut info = match read_info(&dir) {
        Ok(info) => info,
        Err(ThemeError::Missing(_)) => {
            tracing::info!(%folder, reason = "no description", "theme save refused");
            return SaveOutcome::Missing;
        }
        Err(error) => {
            tracing::warn!(%folder, %error, "theme save failed, the description cannot be read");
            return SaveOutcome::Failed;
        }
    };
    let tags = edit.tags.clone().unwrap_or_default();
    let fields = ThemeFields {
        title: edit.title.clone(),
        description: edit.description.clone(),
        author: edit.author.clone(),
        contact: edit.contact.clone(),
        tags: tags.clone(),
        arguments: edit.arguments.clone(),
        source: String::new(),
    };
    if let Err(field) = validate_texts(&fields, info.kind) {
        tracing::info!(%folder, ?field, "theme save refused, a field is not valid");
        return SaveOutcome::Invalid(field);
    }
    // The legacy edit refused arguments of blanks only (it focused the wrong field, but it refused).
    let arguments = edit.arguments.clone().filter(|text| !text.is_empty());
    if info.kind == WallpaperType::Application && arguments.as_deref().is_some_and(|text| text.trim().is_empty()) {
        tracing::info!(%folder, field = ?FieldError::Arguments, "theme save refused, a field is not valid");
        return SaveOutcome::Invalid(FieldError::Arguments);
    }
    let localization = edit.localization.clone().filter(|entries| !entries.is_empty());
    if let Some(entries) = &localization
        && let Err(field) = validate_localization(entries)
    {
        tracing::info!(%folder, ?field, "theme save refused, a language entry is not valid");
        return SaveOutcome::Invalid(field);
    }
    info.title.clone_from(&edit.title);
    info.description.clone_from(&edit.description);
    info.author.clone_from(&edit.author);
    info.contact.clone_from(&edit.contact);
    info.tags = (!tags.is_empty()).then_some(tags);
    if info.kind == WallpaperType::Application {
        info.arguments = arguments;
    }
    // The legacy edit changes only the entry of the language being edited: an entry under a key that is none of the 25 codes is not the
    // dialog's and stays exactly as it was. A known code in another letter case ("tr") is the same language as "TR": the dialog showed it
    // under "TR" and the request carries it there, so the old spelling goes and no duplicate is left beside the new one.
    let mut kept: std::collections::BTreeMap<_, _> = info
        .localization
        .take()
        .unwrap_or_default()
        .into_iter()
        .filter(|(code, _)| known_language_code(code).is_none())
        .collect();
    kept.extend(localization.into_iter().flatten());
    info.localization = (!kept.is_empty()).then_some(kept);
    info.version = increment_version(info.version);
    let part = dir.join(format!("{INFO_FILE}{SAVE_SUFFIX}"));
    let written = write_info(&part, &info).and_then(|()| fs::rename(&part, dir.join(INFO_FILE)));
    if let Err(error) = written {
        let _ = fs::remove_file(&part);
        tracing::warn!(%folder, %error, "theme save failed, the file could not be written");
        return SaveOutcome::Failed;
    }
    tracing::info!(%folder, version = %info.version, "theme saved");
    SaveOutcome::Saved {
        version: info.version.to_string(),
    }
}

/// Exports the theme `folder` of `library` as the archive `destination` (THEM-05): the files of the theme at the root of a `.zip`
/// the legacy app imports, written through `<destination>.part` and a rename ([`compress_theme`]), so the chosen path holds the old
/// file or the new one and never half of one. A theme that carries `SucrosePremium.json` is never exported ([`ExportOutcome::Premium`]).
/// A name that is not one library folder, a link, a folder that is gone, a destination that is not an absolute path (or is longer than
/// [`MAX_PATH_TEXT`]), that is a folder, whose folder does not exist or that lies inside the theme's own folder (the archive would
/// swallow its own partial file) write nothing and answer [`ExportOutcome::Failed`]. The destination is never logged.
pub fn export(folder: &str, destination: &str, library: &Path) -> ExportOutcome {
    if !is_library_folder(folder) {
        tracing::info!(%folder, reason = "not a library folder", "theme export refused");
        return ExportOutcome::Failed;
    }
    let dir = library.join(folder);
    match dir.symlink_metadata() {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
        Ok(_) => {
            tracing::info!(%folder, reason = "not a plain folder", "theme export refused");
            return ExportOutcome::Failed;
        }
        Err(error) => {
            tracing::info!(%folder, %error, reason = "gone", "theme export refused");
            return ExportOutcome::Failed;
        }
    }
    if dir.join(PREMIUM_FILE).exists() {
        tracing::info!(%folder, reason = "premium", "theme export refused");
        return ExportOutcome::Premium;
    }
    let target = Path::new(destination);
    if destination.len() > MAX_PATH_TEXT || !target.is_absolute() || target.file_name().is_none() {
        tracing::info!(%folder, reason = "the destination is not an absolute file path", "theme export refused");
        return ExportOutcome::Failed;
    }
    if target.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        tracing::info!(%folder, reason = "the destination is a folder", "theme export refused");
        return ExportOutcome::Failed;
    }
    let inside = match (target.parent().map(fs::canonicalize), fs::canonicalize(&dir)) {
        (Some(Ok(parent)), Ok(theme)) => parent.starts_with(theme),
        // A destination folder that is not there cannot take the file.
        _ => {
            tracing::info!(%folder, reason = "the destination folder cannot be read", "theme export refused");
            return ExportOutcome::Failed;
        }
    };
    if inside {
        tracing::info!(%folder, reason = "the destination is inside the theme", "theme export refused");
        return ExportOutcome::Failed;
    }
    match compress_theme(&dir, target) {
        Ok(stats) => {
            let bytes = fs::metadata(target).map_or(stats.bytes, |meta| meta.len());
            tracing::info!(%folder, bytes, "theme exported");
            ExportOutcome::Exported {
                path: destination.to_owned(),
            }
        }
        Err(error) => {
            tracing::warn!(%folder, %error, "theme export failed, the archive could not be written");
            ExportOutcome::Failed
        }
    }
}

/// The steps of a publish that reach the store server: the identity check and the upload ([`soferity::check_upload`] and
/// [`soferity::post_upload`] in the product; a fake in tests, so no test reaches the real server, D-03).
pub trait Uploader: Send {
    /// The daily-limit check: 200 when the server agrees, an error (`Status(422)` for a refusal) when it does not.
    ///
    /// # Errors
    ///
    /// The error of the request.
    fn check(&self) -> Result<u16, UploadError>;

    /// Uploads the archive at `path`, sent under `file_name`, to the store category `category`. `progress` gets the bytes sent and the
    /// size; `cancel` stops the upload between two chunks ([`HttpError::Cancelled`]).
    ///
    /// # Errors
    ///
    /// The error of the request.
    fn upload(
        &self,
        category: &str,
        file_name: &str,
        path: &Path,
        cancel: &AtomicBool,
        progress: Progress<'_>,
    ) -> Result<u16, UploadError>;
}

/// How the worker makes an [`Uploader`] for one publish; the arguments are `General.UserAgent` and the installation ID.
type UploaderFactory = dyn Fn(&str, &str) -> Box<dyn Uploader> + Send + Sync;

/// What a publish needs besides the library: its way to the server and the folder of the temporary archive.
struct Publisher {
    uploader: Box<UploaderFactory>,
    temp: PathBuf,
}

/// The real server: one HTTP client of `sucrose-http` and the installation ID of the request (D-43, never logged).
struct SystemUploader {
    client: Client,
    identity: String,
}

impl SystemUploader {
    fn new(user_agent: &str, identity: &str) -> Self {
        Self {
            client: Client::new(Some(user_agent)),
            identity: identity.to_owned(),
        }
    }
}

impl Uploader for SystemUploader {
    fn check(&self) -> Result<u16, UploadError> {
        soferity::check_upload(&self.client, SOFERITY, &self.identity)
    }

    fn upload(
        &self,
        category: &str,
        file_name: &str,
        path: &Path,
        cancel: &AtomicBool,
        progress: Progress<'_>,
    ) -> Result<u16, UploadError> {
        soferity::post_upload(
            &self.client,
            SOFERITY,
            &self.identity,
            category,
            &app_version().to_string(),
            file_name,
            path,
            cancel,
            progress,
        )
    }
}

/// How many times the temporary archive of a publish is deleted before the worker gives up, and how long it waits between two tries.
const DELETE_TRIES: u32 = 20;
const DELETE_WAIT: Duration = Duration::from_millis(50);

/// The temporary archive of a publish: a file in the temp folder named `<cleaned title>.zip` (a `-2`, `-3` ... suffix when that name is
/// taken, so a second Sucrose never overwrites it), deleted, with its `.part` file, when this value drops: on every end, a panic too.
struct TempArchive(PathBuf);

impl TempArchive {
    /// Claims a free name in `dir` for `name` (which ends in `.zip`).
    fn claim(dir: &Path, name: &str) -> io::Result<Self> {
        let stem = name.strip_suffix(".zip").unwrap_or(name);
        for number in 1..=1000_u32 {
            let candidate = if number == 1 {
                name.to_owned()
            } else {
                format!("{stem}-{number}.zip")
            };
            let path = dir.join(candidate);
            match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other("every name for the temporary archive is taken"))
    }
}

impl Drop for TempArchive {
    fn drop(&mut self) {
        let mut part = self.0.as_os_str().to_owned();
        part.push(".part");
        for path in [PathBuf::from(part), self.0.clone()] {
            // A virus scanner may hold the file for a moment right after it was written: Windows then refuses the delete.
            for attempt in 0..DELETE_TRIES {
                match fs::remove_file(&path) {
                    Ok(()) => break,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => break,
                    Err(error) if attempt + 1 == DELETE_TRIES => {
                        tracing::warn!(%error, "the temporary archive of a publish could not be deleted");
                    }
                    Err(_) => thread::sleep(DELETE_WAIT),
                }
            }
        }
    }
}

/// Publishes the theme `folder` of `library` in the store category `category` with the steps of the legacy Theme Sharing dialog, and
/// says each one through `say`: [`PublishStageView::Preparing`], the daily-limit check, the archive in `temp_dir`, its size (at most
/// [`UPLOAD_MAX_BYTES`]), its check with the import's rules ([`validate_archive`]) and the upload with its percent. How it ended
/// ([`PublishStageView::Done`] or one of the refusals) is returned and not said: the caller sends it as the job's last answer. A
/// theme that carries `SucroseStore.json` or `SucrosePremium.json` is [`PublishStageView::Blocked`] before any step, and a
/// `category` that is not 1 to 100 characters without a `/` or a folder that is not a theme of the library is
/// [`PublishStageView::Failed`]. `cancel` is looked at between the steps and inside the upload. The temporary archive is deleted on
/// every end. Nothing is retried, and nothing that is the person's own (title, author, contact, category) is logged.
pub fn publish(
    folder: &str,
    category: &str,
    library: &Path,
    temp_dir: &Path,
    uploader: &dyn Uploader,
    cancel: &AtomicBool,
    say: &dyn Fn(PublishStageView),
) -> PublishStageView {
    publish_within(
        folder,
        category,
        library,
        temp_dir,
        uploader,
        cancel,
        UPLOAD_MAX_BYTES,
        say,
    )
}

/// [`publish`] with the largest archive it uploads as an argument, so a test can reach the size step without a 90 MiB file.
#[allow(clippy::too_many_arguments, reason = "the parts of one publish")]
fn publish_within(
    folder: &str,
    category: &str,
    library: &Path,
    temp_dir: &Path,
    uploader: &dyn Uploader,
    cancel: &AtomicBool,
    limit: u64,
    say: &dyn Fn(PublishStageView),
) -> PublishStageView {
    let say_and_log = |stage: PublishStageView| {
        tracing::info!(stage = ?stage, "publish stage");
        say(stage);
    };
    let end = publish_steps(
        folder,
        category,
        library,
        temp_dir,
        uploader,
        cancel,
        limit,
        &say_and_log,
    );
    tracing::info!(stage = ?end, "publish stage");
    end
}

/// The steps of [`publish`]; the stage that ends it is returned and not said.
#[allow(clippy::too_many_arguments, reason = "the parts of one publish")]
fn publish_steps(
    folder: &str,
    category: &str,
    library: &Path,
    temp_dir: &Path,
    uploader: &dyn Uploader,
    cancel: &AtomicBool,
    limit: u64,
    say: &dyn Fn(PublishStageView),
) -> PublishStageView {
    use PublishStageView as Stage;
    let stopped = || cancel.load(Ordering::Relaxed);
    let failed = Stage::Failed { status: None };
    if !is_library_folder(folder) {
        tracing::info!(%folder, reason = "not a library folder", "theme publish refused");
        return failed;
    }
    let dir = library.join(folder);
    match dir.symlink_metadata() {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
        _ => {
            tracing::info!(%folder, reason = "not a plain folder", "theme publish refused");
            return failed;
        }
    }
    // The legacy order: the store mark is looked at first, then the premium mark.
    if dir.join(STORE_MARKER).exists() {
        tracing::info!(%folder, reason = "installed from the store", "theme publish refused");
        return Stage::Blocked { premium: false };
    }
    if dir.join(PREMIUM_FILE).exists() {
        tracing::info!(%folder, reason = "installed from the premium store", "theme publish refused");
        return Stage::Blocked { premium: true };
    }
    let characters = category.encode_utf16().count();
    if characters == 0 || characters > 100 || category.contains('/') {
        tracing::info!(%folder, reason = "the category is not one the store takes", "theme publish refused");
        return failed;
    }
    let Ok(info) = read_info(&dir) else {
        tracing::info!(%folder, reason = "the theme cannot be read", "theme publish refused");
        return failed;
    };
    say(Stage::Preparing);
    if stopped() {
        return Stage::Cancelled;
    }

    say(Stage::Checking);
    match uploader.check() {
        Ok(status) => tracing::info!(status, "publish check"),
        Err(error) => {
            return match &error {
                DownloadPostError::Http(http) => {
                    match http.kind() {
                        ErrorKind::Status(status) => tracing::info!(status, "publish check"),
                        kind => tracing::info!(?kind, "publish check failed"),
                    }
                    check_end(http)
                }
                DownloadPostError::NotSent(reason) => {
                    tracing::info!(reason, "publish check not sent");
                    Stage::CheckFailed
                }
            };
        }
    }
    if stopped() {
        return Stage::Cancelled;
    }

    say(Stage::Compressing);
    let file_name = format!("{}.zip", file_name_for(&info.title));
    let archive = match TempArchive::claim(temp_dir, &file_name) {
        Ok(archive) => archive,
        Err(error) => {
            tracing::warn!(%error, "the temporary archive of a publish cannot be made");
            return Stage::CompressFailed;
        }
    };
    if let Err(error) = compress_theme(&dir, &archive.0) {
        tracing::warn!(%error, "the archive of a publish could not be written");
        return Stage::CompressFailed;
    }
    if stopped() {
        return Stage::Cancelled;
    }

    say(Stage::Measuring);
    let Ok(size) = fs::metadata(&archive.0).map(|meta| meta.len()) else {
        return Stage::CompressFailed;
    };
    if size > limit {
        tracing::info!(size, "publish stopped, the archive is larger than the store takes");
        return Stage::TooLarge;
    }
    if stopped() {
        return Stage::Cancelled;
    }

    say(Stage::Verifying);
    let code = validate_archive(&archive.0, &app_version(), &sucrose_platform::file_in_use);
    if code != CompatibilityType::Pass {
        tracing::info!(code = %code.legacy_name(), "publish stopped, the archive does not pass the check");
        return Stage::VerifyFailed(code);
    }
    if stopped() {
        return Stage::Cancelled;
    }

    say(Stage::Uploading { percent: 0 });
    let mut last = 0_u8;
    let mut progress = |sent: u64, total: Option<u64>| {
        let percent = match total {
            Some(total) if total > 0 => {
                u8::try_from((u128::from(sent) * 100 / u128::from(total)).min(100)).unwrap_or(100)
            }
            _ => 0,
        };
        if percent != last {
            last = percent;
            say(Stage::Uploading { percent });
        }
    };
    match uploader.upload(category, &file_name, &archive.0, cancel, &mut progress) {
        Ok(status) => {
            tracing::info!(status, "publish upload");
            Stage::Done
        }
        Err(error) => match &error {
            DownloadPostError::Http(http) => {
                match http.kind() {
                    ErrorKind::Status(status) => tracing::info!(status, "publish upload"),
                    kind => tracing::info!(?kind, "publish upload failed"),
                }
                upload_end(http)
            }
            DownloadPostError::NotSent(reason) => {
                tracing::info!(reason, "publish upload not sent");
                failed
            }
        },
    }
}

/// How a limit check that did not succeed ends the publish: a refusal by the server is the daily limit (legacy), a host that cannot be
/// reached is offline, anything else is a failed check.
fn check_end(error: &HttpError) -> PublishStageView {
    match error.kind() {
        ErrorKind::Status(_) => PublishStageView::LimitReached,
        ErrorKind::Unreachable => PublishStageView::Offline,
        _ => PublishStageView::CheckFailed,
    }
}

/// How an upload that did not succeed ends the publish.
fn upload_end(error: &HttpError) -> PublishStageView {
    match error.kind() {
        ErrorKind::Cancelled => PublishStageView::Cancelled,
        ErrorKind::Status(status) => PublishStageView::Failed { status: Some(status) },
        ErrorKind::Unreachable => PublishStageView::Offline,
        _ => PublishStageView::Failed { status: None },
    }
}

/// Deletes the property files of the theme `folder` for good: its cache file and every working copy (what the C# app
/// kept as `<Theme><Type>`). The folder name is checked, so no path leaves the two property folders. A file that cannot be
/// deleted is only logged: the theme is in the bin already.
fn delete_property_files(folder: &str, dirs: &ThemeDirs) {
    let mut files = Vec::new();
    if let Some(cache) = &dirs.properties_cache {
        files.push(cache.join(format!("{folder}.json")));
    }
    if let Some(properties) = &dirs.properties {
        files.extend(
            PropertiesKind::ALL
                .iter()
                .filter_map(|kind| copy_path(properties, folder, *kind)),
        );
    }
    for file in files {
        match fs::remove_file(&file) {
            Ok(()) => tracing::debug!(%folder, "a property file of a deleted theme was deleted"),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => tracing::debug!(%folder, %error, "a property file of a deleted theme could not be deleted"),
        }
    }
}

/// The rows and the end of an import that cannot run (a full queue, a library that is being moved or has no place): every
/// file is answered as a location error, then the run ends with nothing imported.
#[must_use]
pub fn import_unavailable(paths: &[String]) -> Vec<PortalEvent> {
    let total = row_count(paths.len());
    let mut events: Vec<PortalEvent> = paths
        .iter()
        .enumerate()
        .map(|(index, path)| PortalEvent::ImportRow {
            index: row_count(index),
            total,
            file: file_name_of(path),
            outcome: ImportOutcome::LocationError,
        })
        .collect();
    events.push(PortalEvent::ImportDone { imported: 0, total });
    events
}

fn row_count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// The file name of a path as the rows show it: the last part, at most 255 bytes.
fn file_name_of(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let mut end = name.len().min(MAX_FOLDER_NAME);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].to_owned()
}

/// Imports the archives at `paths` into `library` in the order given: each file gets a row with `Running` and a row with how it
/// ended, and the run ends with [`PortalEvent::ImportDone`], returned and not reported (the caller sends it as the job's last
/// answer). `stopping` is asked between files; a service that is closing ends the run without the summary (`None`). A panic in
/// one file is that file's `UnforeseenConsequences`.
fn import_files(
    paths: &[String],
    library: &Path,
    report: &dyn Fn(PortalEvent),
    stopping: &dyn Fn() -> bool,
    caps: &ExtractCaps,
) -> Option<PortalEvent> {
    let total = row_count(paths.len());
    let app = app_version();
    let mut imported = 0_u32;
    for (index, path) in paths.iter().enumerate() {
        if stopping() {
            return None;
        }
        let file = file_name_of(path);
        let row = |outcome: ImportOutcome| PortalEvent::ImportRow {
            index: row_count(index),
            total,
            file: file.clone(),
            outcome,
        };
        report(row(ImportOutcome::Running));
        let outcome = catch_unwind(AssertUnwindSafe(|| import_one(path, library, &app, caps))).unwrap_or_else(|_| {
            tracing::error!(%file, "theme import failed, the import panicked");
            ImportOutcome::Refused(CompatibilityType::UnforeseenConsequences)
        });
        match &outcome {
            ImportOutcome::Imported { folder, .. } => {
                imported += 1;
                tracing::info!(%folder, "theme imported");
            }
            ImportOutcome::Refused(code) => tracing::info!(%file, code = %code.legacy_name(), "theme import"),
            ImportOutcome::LocationError => tracing::warn!(%file, "theme import failed, the library cannot be written"),
            ImportOutcome::Running => {}
        }
        report(row(outcome));
    }
    Some(PortalEvent::ImportDone { imported, total })
}

/// Imports one archive: the legacy check, then the extraction into `<key>.tmp`, the library's own check of the staged folder and
/// the rename to `<key>`. Every failure removes the staging folder, so the library never holds half a theme; an existing theme
/// folder is never written into (the key is new).
fn import_one(path: &str, library: &Path, app: &LegacyVersion, caps: &ExtractCaps) -> ImportOutcome {
    let archive = Path::new(path);
    if !archive.is_absolute() || path.len() > MAX_PATH_TEXT {
        return ImportOutcome::Refused(CompatibilityType::NotFound);
    }
    let code = validate_archive(archive, app, &sucrose_platform::file_in_use);
    if code != CompatibilityType::Pass {
        return ImportOutcome::Refused(code);
    }
    if let Err(error) = fs::create_dir_all(library) {
        tracing::warn!(%error, "the library folder cannot be made for an import");
        return ImportOutcome::LocationError;
    }
    let key = install_key(|key| library.join(key).exists() || library.join(format!("{key}.tmp")).exists());
    let staging = library.join(format!("{key}.tmp"));
    match extract_theme(archive, &staging, caps) {
        Ok(_) => {}
        // The archive is not what the check promised (it changed since, or breaks an extraction rule).
        Err(ExtractError::Refused(_) | ExtractError::Archive) => {
            return ImportOutcome::Refused(CompatibilityType::InvalidFile);
        }
        Err(ExtractError::Io(error)) => {
            tracing::warn!(%error, "an import could not be written to the library");
            let _ = fs::remove_dir_all(&staging);
            return ImportOutcome::LocationError;
        }
    }
    let staged = match check_theme(&staging, app) {
        Ok(theme) => theme,
        Err(reason) => {
            tracing::info!(?reason, "an imported theme did not pass the library check");
            let _ = fs::remove_dir_all(&staging);
            return ImportOutcome::Refused(CompatibilityType::InvalidFile);
        }
    };
    let duplicate = scan(library, app).is_ok_and(|found| {
        found
            .themes
            .iter()
            .any(|theme| theme.info.title == staged.info.title && theme.info.author == staged.info.author)
    });
    if let Err(error) = fs::rename(&staging, library.join(&key)) {
        tracing::warn!(%error, "an imported theme could not be renamed in the library");
        let _ = fs::remove_dir_all(&staging);
        return ImportOutcome::LocationError;
    }
    ImportOutcome::Imported { folder: key, duplicate }
}

/// Creates the theme `view` describes and reports each stage; how it ended ([`CreateStageView::Done`], [`CreateStageView::Failed`]
/// or [`CreateStageView::Cancelled`]) is returned and not reported (the caller sends it as the job's last answer). A panic is a
/// failure of the library. `stopping` is asked between stages; a service that is closing ends the create and leaves nothing behind.
fn create_files(
    view: &CreateThemeView,
    library: &Path,
    report: &dyn Fn(PortalEvent),
    stopping: &dyn Fn() -> bool,
    shell: &Shell,
    known: &KnownFolders,
    cancel: &AtomicBool,
) -> PortalEvent {
    let stage = |stage: CreateStageView| report(PortalEvent::CreateProgress(stage));
    let done = catch_unwind(AssertUnwindSafe(|| {
        create_theme(
            view,
            library,
            &app_version(),
            &stage,
            stopping,
            &Host { shell, known },
            cancel,
        )
    }))
    .unwrap_or_else(|_| {
        tracing::error!("theme create failed, the create panicked");
        Err(CreateFailure::Library.into())
    });
    let end = match done {
        Ok(folder) => {
            tracing::info!(%folder, kind = ?view.kind, "theme created");
            CreateStageView::Done { folder }
        }
        Err(CreateEnd::Failed(failure)) => {
            tracing::info!(reason = ?failure, "theme create failed");
            CreateStageView::Failed(failure)
        }
        Err(CreateEnd::Cancelled) => {
            tracing::info!("theme create cancelled");
            CreateStageView::Cancelled
        }
    };
    PortalEvent::CreateProgress(end)
}

/// What a create asks the OS: the shell's thumbnails and the folders the guard refuses by name.
struct Host<'a> {
    shell: &'a Shell,
    known: &'a KnownFolders,
}

/// How a create that made no theme ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CreateEnd {
    /// It failed for this reason.
    Failed(CreateFailure),
    /// Stop Creating was asked for: nothing was created.
    Cancelled,
}

impl From<CreateFailure> for CreateEnd {
    fn from(failure: CreateFailure) -> Self {
        Self::Failed(failure)
    }
}

/// The staging folder of a create: removed when it drops, unless the create finished and gave it its final name.
struct Staging {
    path: PathBuf,
    armed: bool,
}

impl Drop for Staging {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

/// Removes the staging folders a dead create left in `library`: the folders named `*.tmp` that hold [`CREATE_MARKER`]. A
/// staging folder of the store or of an import has no marker and stays. Only one create runs at a time, so a marked folder
/// found when a create begins belongs to none.
fn remove_stale_staging(library: &Path) {
    let Ok(entries) = fs::read_dir(library) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let is_stale = is_staging(&entry.file_name().to_string_lossy())
            && entry.file_type().is_ok_and(|kind| kind.is_dir())
            && path.join(CREATE_MARKER).is_file();
        if is_stale {
            tracing::info!("theme create removes a staging folder an earlier create left");
            let _ = fs::remove_dir_all(&path);
        }
    }
}

/// Why a picked file cannot be copied: another program holds it, or it cannot be read.
fn read_failure(error: &io::Error) -> CreateFailure {
    if sucrose_platform::file_in_use(error) {
        CreateFailure::Locked
    } else {
        CreateFailure::Access
    }
}

/// The file name a picked file gets inside the theme (`prefix` and its own name), or why it cannot be copied. The service
/// never copies what the request names unless it is an absolute path to a regular file (never a link) with one of
/// `extensions`.
fn check_pick(path: &str, prefix: &str, extensions: &[&str]) -> Result<String, CreateFailure> {
    let source = Path::new(path);
    if !source.is_absolute() || path.len() > MAX_PATH_TEXT || !has_extension(path, extensions) {
        return Err(CreateFailure::Access);
    }
    let meta = source.symlink_metadata().map_err(|error| read_failure(&error))?;
    if !meta.is_file() {
        return Err(CreateFailure::Access);
    }
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| format!("{prefix}{name}"))
        .ok_or(CreateFailure::Access)?;
    if name.len() > MAX_FOLDER_NAME {
        return Err(CreateFailure::Access);
    }
    Ok(name)
}

/// Why [`copy_chunked`] stopped.
#[derive(Debug)]
pub(crate) enum CopyError {
    /// The cancel flag was set; the target holds what was copied so far.
    Cancelled,
    /// The source cannot be opened or read.
    Read(io::Error),
    /// The target cannot be made or written.
    Write(io::Error),
}

/// The size of one piece of a copy: the cancel flag is read between pieces.
const COPY_CHUNK: usize = 256 * 1024;

/// Copies `source` to `target`, which must not exist yet, in pieces, reading `cancel` before each.
pub(crate) fn copy_chunked(source: &Path, target: &Path, cancel: &AtomicBool) -> Result<(), CopyError> {
    let mut from = fs::File::open(source).map_err(CopyError::Read)?;
    let mut to = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(CopyError::Write)?;
    let mut piece = vec![0_u8; COPY_CHUNK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(CopyError::Cancelled);
        }
        let read = match from.read(&mut piece) {
            Ok(0) => return Ok(()),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(CopyError::Read(error)),
        };
        to.write_all(&piece[..read]).map_err(CopyError::Write)?;
    }
}

/// Copies the picked file `source` to `target`, which must not exist yet.
fn copy_pick(source: &Path, target: &Path, cancel: &AtomicBool) -> Result<(), CreateEnd> {
    copy_chunked(source, target, cancel).map_err(|error| match error {
        CopyError::Read(error) => {
            tracing::warn!(%error, "a picked file could not be copied into a created theme");
            read_failure(&error).into()
        }
        CopyError::Write(error) => {
            tracing::warn!(%error, "a created theme cannot be written to the library");
            CreateFailure::Library.into()
        }
        CopyError::Cancelled => CreateEnd::Cancelled,
    })
}

/// Copies the contents of the folder `from` (links skipped) into the staging folder `to`, reading `cancel` between files.
fn copy_folder(from: &Path, to: &Path, cancel: &AtomicBool) -> Result<(), CreateEnd> {
    copy_tree_cancellable(from, to, cancel)
        .map(drop)
        .map_err(|error| match error {
            CopyError::Read(error) => {
                tracing::warn!(%error, "a picked folder could not be copied into a created theme");
                read_failure(&error).into()
            }
            CopyError::Write(error) => {
                tracing::warn!(%error, "a created theme cannot be written to the library");
                CreateFailure::Library.into()
            }
            CopyError::Cancelled => CreateEnd::Cancelled,
        })
}

/// Writes the default `bytes` as the file `name` of the staging folder.
fn write_default(staging: &Path, name: &str, bytes: &[u8]) -> Result<(), CreateFailure> {
    fs::write(staging.join(name), bytes).map_err(|error| {
        tracing::warn!(%error, "a created theme cannot be written to the library");
        CreateFailure::Library
    })
}

/// Makes `Preview.gif` of the staged source `name` of a Gif or Video theme (D-26): of a GIF a smaller copy (the same file when
/// it is small), of a video a short GIF of its frames, or the default preview.
fn generated_preview_of(kind: WallpaperType, staging: &Path, name: &str, cancel: &AtomicBool) -> Result<(), CreateEnd> {
    let (source, out) = (staging.join(name), staging.join(DEFAULT_PREVIEW_NAME));
    let made = if kind == WallpaperType::Video {
        theme_preview::video_preview(&source, &out, cancel)
    } else {
        theme_preview::gif_preview(&source, &out, cancel)
    };
    let label = if kind == WallpaperType::Video { "video" } else { "gif" };
    match made {
        Ok(PreviewOutcome::Copied { bytes, frames }) => {
            tracing::info!(kind = %label, bytes, frames, "theme preview");
            Ok(())
        }
        Ok(PreviewOutcome::Encoded {
            bytes,
            frames,
            halvings,
        }) => {
            tracing::info!(kind = %label, bytes, frames, halvings, "theme preview");
            Ok(())
        }
        Ok(PreviewOutcome::Video { bytes, frames, fps }) => {
            tracing::info!(kind = %label, bytes, frames, fps, "theme preview");
            Ok(())
        }
        Ok(PreviewOutcome::Default(reason)) => {
            tracing::info!(kind = %label, ?reason, "theme preview is the default");
            Ok(())
        }
        Err(PreviewError::Cancelled) => Err(CreateEnd::Cancelled),
        Err(PreviewError::Write(error)) => {
            tracing::warn!(%error, "a created theme cannot be written to the library");
            Err(CreateFailure::Library.into())
        }
    }
}

/// Writes `Thumbnail.jpg` of a Gif or Video theme: the shell's thumbnail of `source` as a JPEG, or the default picture when the shell
/// has none.
fn shell_cover(staging: &Path, source: &Path, shell: &Shell) -> Result<(), CreateFailure> {
    let made = shell(source).and_then(|picture| theme_preview::cover_jpeg(&picture));
    match made {
        Some(jpeg) => {
            tracing::info!(source = %"shell", "theme cover");
            write_default(staging, DEFAULT_COVER_NAME, &jpeg)
        }
        None => {
            tracing::info!(source = %"default", "theme cover");
            write_default(staging, DEFAULT_COVER_NAME, DEFAULT_SHELL_COVER)
        }
    }
}

/// The folder guard (D-25) for the folder of the picked file `source` of a Web or Application theme: a refusal by name or by size
/// is [`CreateFailure::Guard`], a folder that cannot be read is Locked or Access, a stop is [`CreateEnd::Cancelled`]. Nothing is
/// written. A large folder passes (the Portal warned about it).
fn guard_folder(source: &Path, known: &KnownFolders, cancel: &AtomicBool) -> Result<(), CreateEnd> {
    let Some(folder) = source.parent() else {
        return Err(CreateFailure::Access.into());
    };
    match scan_folder(folder, known, GuardLimits::DEFAULT, cancel) {
        Ok(GuardOutcome::Ready { files, bytes }) => {
            tracing::info!(files, bytes, "theme create guard: the folder is ready");
            Ok(())
        }
        Ok(GuardOutcome::Large { files, bytes }) => {
            tracing::info!(files, bytes, "theme create guard: the folder is large");
            Ok(())
        }
        Ok(GuardOutcome::Refused(reason)) => {
            tracing::info!(?reason, "theme create guard: the folder is refused");
            Err(CreateFailure::Guard(reason).into())
        }
        Err(GuardError::Cancelled) => Err(CreateEnd::Cancelled),
        Err(GuardError::Unreadable(error)) => {
            tracing::warn!(%error, "theme create guard: the folder cannot be read");
            Err(read_failure(&error).into())
        }
    }
}

/// Creates one theme in `library`: the fields are checked again, the theme is built in `<key>.tmp` (the picked cover and
/// preview copied as `t_<name>` and `p_<name>`, or the legacy defaults), `SucroseInfo.json` is written as the C# dialog writes
/// it, the library's own check runs on the staged folder and the folder gets its final name. Every failure removes the staging
/// folder. Url, YouTube, Gif, Video, Web and Application themes. A Gif or
/// Video theme's source is copied as `s_<name>`, its cover is the shell's thumbnail of it and its preview a smaller copy of the
/// GIF or a short GIF of the video (D-26). A Web or Application theme copies the whole folder of its picked file into the theme
/// (its contents at the theme root, links skipped) after the folder guard (D-25, `known` is the OS's list of folders it refuses
/// by name); its source is that file's name, an Application theme also keeps its arguments, and the cover and preview are the
/// picked ones or the legacy defaults (the legacy dialog made no shell cover and no generated preview for these two types). The
/// program is copied and never started.
/// Returns the theme's folder name.
fn create_theme(
    view: &CreateThemeView,
    library: &Path,
    app: &LegacyVersion,
    stage: &dyn Fn(CreateStageView),
    stopping: &dyn Fn() -> bool,
    host: &Host<'_>,
    cancel: &AtomicBool,
) -> Result<String, CreateEnd> {
    let (shell, known) = (host.shell, host.known);
    if !matches!(
        view.kind,
        WallpaperType::Url
            | WallpaperType::YouTube
            | WallpaperType::Gif
            | WallpaperType::Video
            | WallpaperType::Web
            | WallpaperType::Application
    ) {
        return Err(CreateFailure::Invalid(FieldError::Source).into());
    }
    // A create that was stopped while it waited behind another job makes nothing at all.
    if cancel.load(Ordering::Relaxed) {
        return Err(CreateEnd::Cancelled);
    }
    let tags: Vec<String> = view.tags.iter().map(|tag| tag.trim().to_owned()).collect();
    let fields = ThemeFields {
        title: view.title.clone(),
        description: view.description.clone(),
        author: view.author.clone(),
        contact: view.contact.clone(),
        tags: tags.clone(),
        arguments: view.arguments.clone(),
        source: view.source.clone(),
    };
    validate_fields(&fields, view.kind).map_err(CreateFailure::Invalid)?;
    // A Gif or Video theme's source is a file: a regular file with the extension of its type (the legacy dialog's rule),
    // copied as `s_<name>`.
    let extensions: &[&str] = match view.kind {
        WallpaperType::Gif => &GIF_EXTENSIONS,
        _ => &VIDEO_EXTENSIONS,
    };
    let gif = matches!(view.kind, WallpaperType::Gif | WallpaperType::Video)
        .then(|| check_pick(&view.source, "s_", extensions).map(|name| (view.source.as_str(), name)))
        .transpose()?;
    // A Web or Application theme's source is a file of a folder, which is copied whole: the file's own name, no prefix.
    let folder = match view.kind {
        WallpaperType::Web => Some(&WEB_EXTENSIONS[..]),
        WallpaperType::Application => Some(&APPLICATION_EXTENSIONS[..]),
        _ => None,
    }
    .map(|extensions| check_pick(&view.source, "", extensions).map(|name| (Path::new(view.source.as_str()), name)))
    .transpose()?;
    let cover = view
        .thumbnail
        .as_deref()
        .map(|path| check_pick(path, "t_", &COVER_EXTENSIONS).map(|name| (path, name)))
        .transpose()?;
    let preview = view
        .preview
        .as_deref()
        .map(|path| check_pick(path, "p_", &PREVIEW_EXTENSIONS).map(|name| (path, name)))
        .transpose()?;

    // The guard runs before anything is written: a refused folder leaves not even the library folder behind.
    if let Some((path, _)) = &folder {
        guard_folder(path, known, cancel)?;
    }
    fs::create_dir_all(library).map_err(|error| {
        tracing::warn!(%error, "the library folder cannot be made for a create");
        CreateFailure::Library
    })?;
    remove_stale_staging(library);
    let key = install_key(|key| library.join(key).exists() || library.join(format!("{key}.tmp")).exists());
    let mut staging = Staging {
        path: library.join(format!("{key}.tmp")),
        armed: false,
    };
    fs::create_dir(&staging.path).map_err(|error| {
        tracing::warn!(%error, "a staging folder cannot be made for a create");
        CreateFailure::Library
    })?;
    staging.armed = true;
    write_default(&staging.path, CREATE_MARKER, b"")?;
    stage(CreateStageView::Copying);
    if let Some((path, name)) = &gif {
        copy_pick(Path::new(path), &staging.path.join(name), cancel)?;
    }
    if let Some((path, _)) = &folder
        && let Some(parent) = path.parent()
    {
        copy_folder(parent, &staging.path, cancel)?;
    }

    let step = |next: CreateStageView| -> Result<(), CreateEnd> {
        if cancel.load(Ordering::Relaxed) {
            return Err(CreateEnd::Cancelled);
        }
        if stopping() {
            return Err(CreateFailure::Library.into());
        }
        stage(next);
        Ok(())
    };
    step(CreateStageView::Preview)?;
    let preview_name = match &preview {
        Some((path, name)) => {
            copy_pick(Path::new(path), &staging.path.join(name), cancel)?;
            name.clone()
        }
        None => {
            match &gif {
                // D-26: the preview of a Gif theme is a smaller copy of its GIF, of a Video theme a short GIF of the video
                // (the staged copy, which this worker owns).
                Some((_, name)) => generated_preview_of(view.kind, &staging.path, name, cancel)?,
                None => write_default(&staging.path, DEFAULT_PREVIEW_NAME, DEFAULT_PREVIEW)?,
            }
            DEFAULT_PREVIEW_NAME.to_owned()
        }
    };
    step(CreateStageView::Cover)?;
    let cover_name = match &cover {
        Some((path, name)) => {
            copy_pick(Path::new(path), &staging.path.join(name), cancel)?;
            name.clone()
        }
        None => {
            match &gif {
                // The legacy rule: the shell's thumbnail of the source, else the default picture of the Portal.
                Some((path, _)) => shell_cover(&staging.path, Path::new(path), shell)?,
                None => write_default(&staging.path, DEFAULT_COVER_NAME, DEFAULT_COVER)?,
            }
            DEFAULT_COVER_NAME.to_owned()
        }
    };
    step(CreateStageView::Writing)?;
    let info = SucroseInfo {
        app_version: *app,
        version: LegacyVersion::new(1, 0, 0, 0),
        title: view.title.clone(),
        thumbnail: cover_name,
        preview: preview_name,
        description: view.description.clone(),
        author: view.author.clone(),
        license: None,
        contact: view.contact.clone(),
        kind: view.kind,
        source: gif
            .as_ref()
            .map(|(_, name)| name)
            .or(folder.as_ref().map(|(_, name)| name))
            .map_or_else(|| view.source.clone(), Clone::clone),
        tags: Some(tags),
        // Only an Application theme has arguments; none typed is no arguments.
        arguments: if view.kind == WallpaperType::Application {
            view.arguments.clone().filter(|arguments| !arguments.trim().is_empty())
        } else {
            None
        },
        localization: None,
        extra: serde_json::Map::new(),
    };
    write_info(&staging.path.join(INFO_FILE), &info).map_err(|error| {
        tracing::warn!(%error, "a created theme cannot be written to the library");
        CreateFailure::Library
    })?;
    if let Err(reason) = check_theme(&staging.path, app) {
        tracing::warn!(?reason, "a created theme did not pass the library check");
        return Err(CreateFailure::Library.into());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(CreateEnd::Cancelled);
    }
    if stopping() {
        return Err(CreateFailure::Library.into());
    }
    fs::remove_file(staging.path.join(CREATE_MARKER)).map_err(|error| {
        tracing::warn!(%error, "a created theme cannot be written to the library");
        CreateFailure::Library
    })?;
    fs::rename(&staging.path, library.join(&key)).map_err(|error| {
        tracing::warn!(%error, "a created theme could not be renamed in the library");
        CreateFailure::Library
    })?;
    staging.armed = false;
    Ok(key)
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, atomic::AtomicU32};

    use sucrose_core::{
        guard::{GuardRefusal, KnownFolder},
        theme::{check_selected, read_info},
    };

    use super::*;

    /// A scratch tree of its own, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-theme-ops-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("the scratch folder can be created");
            Self(dir)
        }

        fn path(&self, relative: &str) -> PathBuf {
            self.0.join(relative)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A fake bin: moves a folder into its own scratch folder (so the test sees where it went) and fails when told to.
    struct FakeBin {
        into: PathBuf,
        fail: bool,
        moved: Mutex<Vec<PathBuf>>,
    }

    impl FakeBin {
        fn new(scratch: &Scratch, fail: bool) -> Self {
            let into = scratch.path("bin");
            fs::create_dir_all(&into).expect("the fake bin can be created");
            Self {
                into,
                fail,
                moved: Mutex::new(Vec::new()),
            }
        }

        /// The folder names handed to the bin, in order.
        fn names(&self) -> Vec<String> {
            self.moved
                .lock()
                .expect("the record is readable")
                .iter()
                .filter_map(|path| path.file_name().map(|name| name.to_string_lossy().into_owned()))
                .collect()
        }
    }

    impl Trash for FakeBin {
        fn move_to_trash(&self, path: &Path) -> Result<(), String> {
            if self.fail {
                return Err("the bin is full".to_owned());
            }
            let name = path.file_name().ok_or("no name")?;
            fs::rename(path, self.into.join(name)).map_err(|error| error.to_string())?;
            self.moved
                .lock()
                .expect("the record is writable")
                .push(path.to_path_buf());
            Ok(())
        }
    }

    /// A library with the theme folders `names`, the two property folders and the dirs that name them.
    fn scene(scratch: &Scratch, names: &[&str]) -> ThemeDirs {
        let library = scratch.path("Library");
        for name in names {
            let dir = library.join(name);
            fs::create_dir_all(dir.join("assets")).expect("the theme folder can be created");
            fs::write(dir.join("SucroseInfo.json"), b"{}").expect("the info file can be written");
            fs::write(dir.join("assets").join("video.mp4"), b"0123456789").expect("the nested file can be written");
        }
        fs::create_dir_all(scratch.path("Cache/Properties")).expect("the cache folder can be created");
        fs::create_dir_all(scratch.path("Properties")).expect("the properties folder can be created");
        ThemeDirs {
            library,
            properties_cache: Some(scratch.path("Cache/Properties")),
            properties: Some(scratch.path("Properties")),
        }
    }

    fn write_properties(scratch: &Scratch, folder: &str) {
        fs::write(scratch.path(&format!("Cache/Properties/{folder}.json")), b"{}").expect("the cache file");
        for kind in ["Base", "WebView", "CefSharp", "MpvPlayer"] {
            fs::write(scratch.path(&format!("Properties/{folder}{kind}")), b"{}").expect("a working copy");
        }
    }

    fn property_files(scratch: &Scratch, folder: &str) -> usize {
        let cache = usize::from(scratch.path(&format!("Cache/Properties/{folder}.json")).exists());
        let copies = fs::read_dir(scratch.path("Properties"))
            .expect("the properties folder is readable")
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(folder))
            .count();
        cache + copies
    }

    /// Makes a symbolic link to a folder at `at`; `false` when this system does not let the test do that (Windows needs
    /// a privilege for it).
    fn make_link(target: &Path, at: &Path) -> bool {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, at);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(target, at);
        made.is_ok()
    }

    #[test]
    fn theme_ops_delete_moves_the_folder_and_its_property_files() {
        let scratch = Scratch::new("delete");
        let dirs = scene(&scratch, &["AbCdEfGhIjKlMnOpQrStUvWxY", "OtherThemeKeyOtherThemeK"]);
        write_properties(&scratch, "AbCdEfGhIjKlMnOpQrStUvWxY");
        write_properties(&scratch, "OtherThemeKeyOtherThemeK");
        let bin = FakeBin::new(&scratch, false);

        let outcome = delete("AbCdEfGhIjKlMnOpQrStUvWxY", &dirs, &bin);

        assert_eq!(outcome, DeleteOutcome::Deleted);
        assert_eq!(
            bin.names(),
            ["AbCdEfGhIjKlMnOpQrStUvWxY"],
            "the folder went to the bin, once"
        );
        assert!(!dirs.library.join("AbCdEfGhIjKlMnOpQrStUvWxY").exists());
        assert!(
            scratch.path("bin/AbCdEfGhIjKlMnOpQrStUvWxY/assets/video.mp4").is_file(),
            "the whole folder moved, not copied or emptied"
        );
        assert_eq!(
            property_files(&scratch, "AbCdEfGhIjKlMnOpQrStUvWxY"),
            0,
            "cache file and every copy are gone"
        );
        assert!(
            dirs.library.join("OtherThemeKeyOtherThemeK").is_dir(),
            "another theme stays"
        );
        assert_eq!(
            property_files(&scratch, "OtherThemeKeyOtherThemeK"),
            5,
            "another theme's files stay"
        );
    }

    #[test]
    fn theme_ops_delete_refuses_a_path_a_staging_folder_and_a_link() {
        let scratch = Scratch::new("refuse");
        let dirs = scene(&scratch, &["theme", "theme.tmp"]);
        let outside = scratch.path("outside");
        fs::create_dir_all(&outside).expect("the outside folder can be created");
        write_properties(&scratch, "theme");
        let bin = FakeBin::new(&scratch, false);

        for name in [
            "",
            ".",
            "..",
            "../outside",
            "..\\outside",
            "theme/assets",
            "theme\\assets",
            "C:theme",
            "C:\\theme",
            "/theme",
            "theme:stream",
            "theme.tmp",
            "THEME.TMP",
            "theme.tmp.",
            "theme ",
            "theme\0",
        ] {
            assert_eq!(delete(name, &dirs, &bin), DeleteOutcome::Missing, "{name:?}");
        }
        let absolute = outside.to_string_lossy().into_owned();
        assert_eq!(
            delete(&absolute, &dirs, &bin),
            DeleteOutcome::Missing,
            "an absolute path"
        );
        assert!(bin.names().is_empty(), "nothing reached the bin");
        assert!(outside.is_dir());
        assert!(dirs.library.join("theme").is_dir());
        assert!(
            dirs.library.join("theme.tmp").is_dir(),
            "a staging folder is never touched"
        );
        assert_eq!(property_files(&scratch, "theme"), 5);

        // A link in the library is never followed or moved (the test is skipped where this system forbids links).
        fs::write(outside.join("keep.txt"), b"x").expect("a file outside");
        if make_link(&outside, &dirs.library.join("linked")) {
            assert_eq!(delete("linked", &dirs, &bin), DeleteOutcome::Missing);
            assert!(bin.names().is_empty(), "the link was not handed to the bin");
            assert!(
                outside.join("keep.txt").is_file(),
                "what the link points at is untouched"
            );
            assert!(
                dirs.library.join("linked").symlink_metadata().is_ok(),
                "the link itself stays"
            );
        }
        // A file named like a theme is no theme.
        fs::write(dirs.library.join("file"), b"x").expect("a file in the library");
        assert_eq!(delete("file", &dirs, &bin), DeleteOutcome::Missing);
        assert!(dirs.library.join("file").is_file());
    }

    #[test]
    fn theme_ops_delete_of_a_missing_folder_is_missing() {
        let scratch = Scratch::new("missing");
        let dirs = scene(&scratch, &["theme"]);
        write_properties(&scratch, "gone");
        let bin = FakeBin::new(&scratch, false);

        assert_eq!(delete("gone", &dirs, &bin), DeleteOutcome::Missing);

        assert!(bin.names().is_empty());
        assert!(dirs.library.join("theme").is_dir());
        assert_eq!(
            property_files(&scratch, "gone"),
            5,
            "the property files of a name that is no theme are not this delete's to remove"
        );
        let nowhere = ThemeDirs {
            library: scratch.path("no-library"),
            properties_cache: None,
            properties: None,
        };
        assert_eq!(
            delete("theme", &nowhere, &bin),
            DeleteOutcome::Missing,
            "no library, no theme"
        );
    }

    #[test]
    fn theme_ops_a_refused_bin_keeps_the_folder_and_answers_failed() {
        let scratch = Scratch::new("refused-bin");
        let dirs = scene(&scratch, &["theme"]);
        write_properties(&scratch, "theme");
        let bin = FakeBin::new(&scratch, true);

        assert_eq!(delete("theme", &dirs, &bin), DeleteOutcome::Failed);

        assert!(
            dirs.library.join("theme/SucroseInfo.json").is_file(),
            "the theme stays whole"
        );
        assert_eq!(property_files(&scratch, "theme"), 5, "its property files stay");
    }

    /// Reads the answers of a worker under test.
    type Answers = Arc<Mutex<Vec<(String, DeleteOutcome)>>>;

    fn collecting() -> (Answers, Arc<Report>) {
        let answers = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&answers);
        let report: Arc<Report> = Arc::new(move |event, _| {
            if let PortalEvent::ThemeDeleted { folder, outcome } = event {
                sink.lock().expect("the answers are writable").push((folder, outcome));
            }
        });
        (answers, report)
    }

    fn wait_until(what: &str, condition: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !condition() {
            assert!(Instant::now() < deadline, "{what} did not happen in time");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn theme_ops_worker_ends_when_idle() {
        let scratch = Scratch::new("worker");
        let dirs = scene(&scratch, &["one", "two"]);
        let bin = Arc::new(FakeBin::new(&scratch, false));
        let (answers, report) = collecting();
        let worker = ThemeWorker::with_idle(Arc::clone(&bin) as Arc<Bin>, report, Duration::from_millis(150));
        assert!(!worker.is_running(), "no thread exists before the first job");

        worker.delete("one".to_owned(), dirs.clone());
        assert!(worker.is_running(), "the first job starts the worker");
        wait_until("the first answer", || answers.lock().expect("readable").len() == 1);
        wait_until("the idle end", || !worker.is_running());

        worker.delete("two".to_owned(), dirs);
        assert!(worker.is_running(), "the next job starts a new worker");
        wait_until("the second answer", || answers.lock().expect("readable").len() == 2);
        wait_until("the second idle end", || !worker.is_running());
        assert_eq!(
            *answers.lock().expect("readable"),
            [
                ("one".to_owned(), DeleteOutcome::Deleted),
                ("two".to_owned(), DeleteOutcome::Deleted)
            ]
        );
    }

    #[test]
    fn theme_ops_jobs_run_in_arrival_order_and_a_second_delete_answers_missing() {
        let scratch = Scratch::new("order");
        let dirs = scene(&scratch, &["one"]);
        let bin = Arc::new(FakeBin::new(&scratch, false));
        let (answers, report) = collecting();
        let worker = ThemeWorker::with_idle(Arc::clone(&bin) as Arc<Bin>, report, Duration::from_millis(100));

        worker.delete("one".to_owned(), dirs.clone());
        worker.delete("one".to_owned(), dirs.clone());
        worker.delete("none".to_owned(), dirs);
        wait_until("three answers", || answers.lock().expect("readable").len() == 3);

        assert_eq!(
            *answers.lock().expect("readable"),
            [
                ("one".to_owned(), DeleteOutcome::Deleted),
                ("one".to_owned(), DeleteOutcome::Missing),
                ("none".to_owned(), DeleteOutcome::Missing)
            ]
        );
        assert_eq!(bin.names(), ["one"], "the bin got the folder once");
        worker.stop();
        wait_until("the end", || !worker.is_running());
        worker.delete(
            "late".to_owned(),
            ThemeDirs {
                library: scratch.path("Library"),
                properties_cache: None,
                properties: None,
            },
        );
        assert!(!worker.is_running(), "a closing worker takes no job");
    }

    // ----- the import job (05-40) -----

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = !0_u32;
        for byte in data {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    /// The bytes of a stored (uncompressed) zip with these entries: name, content and the Unix mode of the entry (0 for none).
    /// Written by hand so the test can name an entry as it likes.
    fn stored_zip(entries: &[(&str, &[u8], u32)]) -> Vec<u8> {
        fn word(out: &mut Vec<u8>, value: u32) {
            out.extend_from_slice(&value.to_le_bytes());
        }
        fn half(out: &mut Vec<u8>, value: u16) {
            out.extend_from_slice(&value.to_le_bytes());
        }
        let (mut out, mut central) = (Vec::new(), Vec::new());
        for (name, data, mode) in entries {
            let offset = u32::try_from(out.len()).expect("small");
            let length = u32::try_from(data.len()).expect("small");
            let name_length = u16::try_from(name.len()).expect("short");
            word(&mut out, 0x0403_4B50);
            half(&mut out, 20);
            half(&mut out, 0);
            half(&mut out, 0);
            half(&mut out, 0);
            half(&mut out, 0x21);
            word(&mut out, crc32(data));
            word(&mut out, length);
            word(&mut out, length);
            half(&mut out, name_length);
            half(&mut out, 0);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);

            word(&mut central, 0x0201_4B50);
            half(&mut central, (3 << 8) | 20);
            half(&mut central, 20);
            half(&mut central, 0);
            half(&mut central, 0);
            half(&mut central, 0);
            half(&mut central, 0x21);
            word(&mut central, crc32(data));
            word(&mut central, length);
            word(&mut central, length);
            half(&mut central, name_length);
            half(&mut central, 0);
            half(&mut central, 0);
            half(&mut central, 0);
            half(&mut central, 0);
            word(&mut central, mode << 16);
            word(&mut central, offset);
            central.extend_from_slice(name.as_bytes());
        }
        let start = u32::try_from(out.len()).expect("small");
        let size = u32::try_from(central.len()).expect("small");
        let count = u16::try_from(entries.len()).expect("few");
        out.extend_from_slice(&central);
        word(&mut out, 0x0605_4B50);
        half(&mut out, 0);
        half(&mut out, 0);
        half(&mut out, count);
        half(&mut out, count);
        word(&mut out, size);
        word(&mut out, start);
        half(&mut out, 0);
        out
    }

    /// The entries of a valid Gif theme with this title and author.
    fn theme_entries(title: &str, author: &str) -> Vec<(String, Vec<u8>, u32)> {
        let info = format!(
            r#"{{"AppVersion":"1.0.0.0","Version":"1.0.0.0","Title":"{title}","Thumbnail":"thumb.png","Preview":"prev.gif","Description":"A theme made for a test","Author":"{author}","License":null,"Contact":"someone@example.com","Type":0,"Source":"a.gif","Tags":["one"],"Arguments":null}}"#
        );
        vec![
            ("SucroseInfo.json".to_owned(), info.into_bytes(), 0),
            ("thumb.png".to_owned(), b"thumb".to_vec(), 0),
            ("prev.gif".to_owned(), b"prev".to_vec(), 0),
            ("a.gif".to_owned(), b"gif".to_vec(), 0),
        ]
    }

    fn write_archive(scratch: &Scratch, name: &str, entries: &[(String, Vec<u8>, u32)]) -> String {
        let borrowed: Vec<(&str, &[u8], u32)> = entries
            .iter()
            .map(|(name, data, mode)| (name.as_str(), data.as_slice(), *mode))
            .collect();
        let path = scratch.path(name);
        fs::write(&path, stored_zip(&borrowed)).expect("the archive is written");
        path.to_string_lossy().into_owned()
    }

    /// Runs an import and returns the events it sent.
    fn run_import(paths: &[String], library: &Path) -> Vec<PortalEvent> {
        let events = Mutex::new(Vec::new());
        let report = |event: PortalEvent| events.lock().expect("the events are writable").push(event);
        let done = import_files(paths, library, &report, &|| false, &ExtractCaps::DEFAULT);
        report(done.expect("a run that is not stopped ends with its summary"));
        events.into_inner().expect("the events are readable")
    }

    fn row(index: u32, total: u32, file: &str, outcome: ImportOutcome) -> PortalEvent {
        PortalEvent::ImportRow {
            index,
            total,
            file: file.to_owned(),
            outcome,
        }
    }

    fn folders(library: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(library)
            .expect("the library reads")
            .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn theme_ops_import_stages_checks_and_renames() {
        let scratch = Scratch::new("import-ok");
        let library = scratch.path("Library");
        let good = write_archive(&scratch, "Theme One.zip", &theme_entries("One", "Someone"));
        let text = scratch.path("not-a-theme.zip");
        fs::write(&text, "this is not an archive").expect("a text file");

        let events = run_import(
            &[
                good,
                text.to_string_lossy().into_owned(),
                scratch.path("missing.zip").to_string_lossy().into_owned(),
                "relative.zip".to_owned(),
            ],
            &library,
        );

        let [
            running,
            PortalEvent::ImportRow {
                outcome: ImportOutcome::Imported { folder, duplicate },
                ..
            },
            rest @ ..,
        ] = events.as_slice()
        else {
            panic!("the first file is imported: {events:?}");
        };
        assert_eq!(running, &row(0, 4, "Theme One.zip", ImportOutcome::Running));
        assert!(!duplicate);
        assert_eq!(folder.len(), 25);
        assert!(folder.bytes().all(|byte| byte.is_ascii_alphanumeric()), "{folder}");
        assert_eq!(
            rest,
            [
                row(1, 4, "not-a-theme.zip", ImportOutcome::Running),
                row(
                    1,
                    4,
                    "not-a-theme.zip",
                    ImportOutcome::Refused(CompatibilityType::ZipType)
                ),
                row(2, 4, "missing.zip", ImportOutcome::Running),
                row(2, 4, "missing.zip", ImportOutcome::Refused(CompatibilityType::NotFound)),
                row(3, 4, "relative.zip", ImportOutcome::Running),
                row(
                    3,
                    4,
                    "relative.zip",
                    ImportOutcome::Refused(CompatibilityType::NotFound)
                ),
                PortalEvent::ImportDone { imported: 1, total: 4 },
            ],
            "every file is answered in order, then the summary"
        );
        assert_eq!(
            folders(&library).as_slice(),
            std::slice::from_ref(folder),
            "only the finished folder, no .tmp"
        );
        for name in ["SucroseInfo.json", "thumb.png", "prev.gif", "a.gif"] {
            assert!(library.join(folder).join(name).is_file(), "{name}");
        }
        assert!(check_theme(&library.join(folder), &app_version()).is_ok());
    }

    #[test]
    fn theme_ops_import_removes_the_staging_folder_on_failure() {
        let scratch = Scratch::new("import-fail");
        let library = scratch.path("Library");
        fs::create_dir_all(&library).expect("the library");

        // A link entry passes the legacy check (which does not look at entry kinds) and breaks the extraction rule.
        let mut with_link = theme_entries("One", "Someone");
        with_link.push(("link".to_owned(), b"target".to_vec(), 0o120_777));
        let linked = write_archive(&scratch, "linked.zip", &with_link);
        // The same for a name that leaves the folder.
        let mut with_slip = theme_entries("One", "Someone");
        with_slip.push(("../evil.txt".to_owned(), b"x".to_vec(), 0));
        let slipped = write_archive(&scratch, "slipped.zip", &with_slip);

        let events = run_import(&[linked, slipped], &library);

        assert_eq!(
            events,
            [
                row(0, 2, "linked.zip", ImportOutcome::Running),
                row(
                    0,
                    2,
                    "linked.zip",
                    ImportOutcome::Refused(CompatibilityType::InvalidFile)
                ),
                row(1, 2, "slipped.zip", ImportOutcome::Running),
                row(
                    1,
                    2,
                    "slipped.zip",
                    ImportOutcome::Refused(CompatibilityType::InvalidFile)
                ),
                PortalEvent::ImportDone { imported: 0, total: 2 },
            ]
        );
        assert!(folders(&library).is_empty(), "the library never holds half a theme");
        assert!(
            !scratch.path("evil.txt").exists(),
            "nothing is written outside the staging folder"
        );

        // A library that cannot be made (its parent is a file) is a location error.
        fs::write(scratch.path("blocker"), "a file").expect("a file");
        let good = write_archive(&scratch, "good.zip", &theme_entries("One", "Someone"));
        let events = run_import(&[good], &scratch.path("blocker").join("Library"));
        assert_eq!(
            events[1],
            row(0, 1, "good.zip", ImportOutcome::LocationError),
            "{events:?}"
        );
    }

    #[test]
    fn theme_ops_import_marks_a_duplicate_title_and_author() {
        let scratch = Scratch::new("import-duplicate");
        let library = scratch.path("Library");
        let one = write_archive(&scratch, "one.zip", &theme_entries("Same title", "Same author"));
        let other_author = write_archive(&scratch, "other.zip", &theme_entries("Same title", "Another author"));

        let events = run_import(&[one.clone(), one, other_author], &library);

        let outcomes: Vec<&ImportOutcome> = events
            .iter()
            .filter_map(|event| match event {
                PortalEvent::ImportRow { outcome, .. } if *outcome != ImportOutcome::Running => Some(outcome),
                _ => None,
            })
            .collect();
        let flags: Vec<bool> = outcomes
            .iter()
            .map(|outcome| match outcome {
                ImportOutcome::Imported { duplicate, .. } => *duplicate,
                other => panic!("every file is imported: {other:?}"),
            })
            .collect();
        assert_eq!(
            flags,
            [false, true, false],
            "the same title and author is a duplicate; another author is not"
        );
        assert_eq!(
            folders(&library).len(),
            3,
            "an archive imported twice gives two themes in two folders"
        );
        assert_eq!(events.last(), Some(&PortalEvent::ImportDone { imported: 3, total: 3 }));
    }

    #[test]
    fn theme_ops_import_ends_without_a_summary_when_the_service_closes() {
        let scratch = Scratch::new("import-closing");
        let library = scratch.path("Library");
        let good = write_archive(&scratch, "good.zip", &theme_entries("One", "Someone"));
        let events = Mutex::new(Vec::new());
        let report = |event: PortalEvent| events.lock().expect("the events are writable").push(event);

        let done = import_files(&[good], &library, &report, &|| true, &ExtractCaps::DEFAULT);

        assert!(done.is_none(), "no summary");
        assert!(events.lock().expect("the events are readable").is_empty());
        assert!(!library.exists(), "nothing was started");
    }

    #[test]
    fn theme_ops_two_imports_run_one_after_the_other_in_order() {
        let scratch = Scratch::new("import-order");
        let library = scratch.path("Library");
        let one = write_archive(&scratch, "one.zip", &theme_entries("One", "Someone"));
        let two = write_archive(&scratch, "two.zip", &theme_entries("Two", "Someone"));
        let bin = Arc::new(FakeBin::new(&scratch, false));
        let events = Arc::new(Mutex::new(Vec::new()));
        let report: Arc<Report> = {
            let events = Arc::clone(&events);
            Arc::new(move |event, _| events.lock().expect("the events are writable").push(event))
        };
        let worker = ThemeWorker::with_idle(Arc::clone(&bin) as Arc<Bin>, report, Duration::from_millis(150));

        worker.import(vec![one], library.clone());
        worker.import(vec![two], library.clone());
        let deadline = Instant::now() + Duration::from_secs(20);
        let finished = || {
            events
                .lock()
                .expect("the events are readable")
                .iter()
                .filter(|event| matches!(event, PortalEvent::ImportDone { .. }))
                .count()
        };
        while finished() < 2 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }

        let seen = events.lock().expect("the events are readable").clone();
        let kinds: Vec<String> = seen
            .iter()
            .map(|event| match event {
                PortalEvent::ImportRow { file, outcome, .. } => {
                    format!("{file}:{}", matches!(outcome, ImportOutcome::Running))
                }
                PortalEvent::ImportDone { imported, total } => format!("done {imported}/{total}"),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "one.zip:true",
                "one.zip:false",
                "done 1/1",
                "two.zip:true",
                "two.zip:false",
                "done 1/1"
            ],
            "the second import waits for the first"
        );
        assert_eq!(folders(&library).len(), 2);
    }

    /// A valid Url theme request with the defaults picked.
    fn url_view() -> CreateThemeView {
        CreateThemeView {
            kind: WallpaperType::Url,
            source: "https://example.com/page".to_owned(),
            thumbnail: None,
            preview: None,
            title: "A created theme".to_owned(),
            description: "Made by a test.".to_owned(),
            author: "Sucrose".to_owned(),
            contact: "https://example.com/me".to_owned(),
            tags: Vec::new(),
            arguments: None,
        }
    }

    /// Runs a create and returns the stages it sent.
    fn run_create(view: &CreateThemeView, library: &Path) -> Vec<CreateStageView> {
        run_create_until(view, library, &|| false)
    }

    fn run_create_until(view: &CreateThemeView, library: &Path, stopping: &dyn Fn() -> bool) -> Vec<CreateStageView> {
        run_create_with(view, library, stopping, &|_| None)
    }

    /// Runs a create with `shell` as the OS shell's thumbnail and returns the stages it sent.
    fn run_create_with(
        view: &CreateThemeView,
        library: &Path,
        stopping: &dyn Fn() -> bool,
        shell: &Shell,
    ) -> Vec<CreateStageView> {
        let events = Mutex::new(Vec::new());
        let report = |event: PortalEvent| {
            let PortalEvent::CreateProgress(stage) = event else {
                panic!("a create answers with CreateProgress only: {event:?}");
            };
            events.lock().expect("the events are writable").push(stage);
        };
        report(create_files(
            view,
            library,
            &report,
            stopping,
            shell,
            &KnownFolders::default(),
            &AtomicBool::new(false),
        ));
        events.into_inner().expect("the events are readable")
    }

    /// The folder a create ended with, or a failure of the test.
    fn created_folder(stages: &[CreateStageView]) -> String {
        match stages.last() {
            Some(CreateStageView::Done { folder }) => folder.clone(),
            other => panic!("the create did not end Done: {other:?} in {stages:?}"),
        }
    }

    #[test]
    fn theme_ops_create_writes_the_legacy_info_and_the_defaults() {
        let scratch = Scratch::new("create-info");
        let library = scratch.path("Library");
        let mut view = url_view();
        view.tags = vec!["first".to_owned(), "second".to_owned()];

        let stages = run_create(&view, &library);

        let folder = created_folder(&stages);
        assert_eq!(
            stages[..stages.len() - 1],
            [
                CreateStageView::Copying,
                CreateStageView::Preview,
                CreateStageView::Cover,
                CreateStageView::Writing,
            ],
            "the stages arrive in the fixed order"
        );
        assert_eq!(folder.len(), 25);
        assert!(folder.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_eq!(
            folders(&library),
            std::slice::from_ref(&folder),
            "the library holds the finished folder only, no .tmp"
        );
        let theme = library.join(&folder);
        assert_eq!(
            fs::read(theme.join("Thumbnail.jpg")).expect("the cover"),
            DEFAULT_COVER,
            "the default cover is the legacy one"
        );
        assert_eq!(
            fs::read(theme.join("Preview.gif")).expect("the preview"),
            DEFAULT_PREVIEW,
            "the default preview is the legacy one"
        );
        assert!(
            !theme.join(CREATE_MARKER).exists(),
            "the marker does not reach the theme"
        );

        // The text the C# dialog writes: the keys in the legacy order, CRLF, no BOM, nulls explicit.
        let text = fs::read_to_string(theme.join("SucroseInfo.json")).expect("the info");
        assert!(!text.starts_with('\u{FEFF}'));
        assert!(
            text.contains("\r\n") && !text.replace("\r\n", "").contains('\n'),
            "CRLF only"
        );
        let keys = [
            "\"AppVersion\"",
            "\"Version\": \"1.0.0.0\"",
            "\"Title\": \"A created theme\"",
            "\"Thumbnail\": \"Thumbnail.jpg\"",
            "\"Preview\": \"Preview.gif\"",
            "\"Description\"",
            "\"Author\"",
            "\"License\": null",
            "\"Contact\"",
            "\"Type\": 1",
            "\"Source\": \"https://example.com/page\"",
            "\"Tags\": [\r\n    \"first\",\r\n    \"second\"\r\n  ]",
            "\"Arguments\": null",
            "\"Localization\": null",
        ];
        let mut at = 0;
        for key in keys {
            let found = text[at..]
                .find(key)
                .unwrap_or_else(|| panic!("{key} is missing or out of order in {text}"));
            at += found + key.len();
        }
        let info = read_info(&theme).expect("the info reads back");
        assert_eq!(info.app_version, app_version());
        assert_eq!(info.kind, WallpaperType::Url);
        assert_eq!(
            info.tags,
            Some(vec!["first".to_owned(), "second".to_owned()]),
            "in the order typed"
        );
        assert!(check_theme(&theme, &app_version()).is_ok(), "the library accepts it");

        // No tags: an empty list, not null. The same request again is another theme in another folder (as the dialog did).
        let again = created_folder(&run_create(&url_view(), &library));
        assert_ne!(again, folder);
        let text = fs::read_to_string(library.join(&again).join("SucroseInfo.json")).expect("the info");
        assert!(text.contains("\"Tags\": []"), "{text}");
        assert_eq!(folders(&library).len(), 2);
    }

    #[test]
    fn theme_ops_create_refuses_invalid_fields_and_writes_nothing() {
        let scratch = Scratch::new("create-invalid");
        let library = scratch.path("Library");
        type Change = fn(&mut CreateThemeView);
        let cases: [(Change, FieldError); 8] = [
            (|v| v.title.clear(), FieldError::Title),
            (|v| v.description = "d".repeat(501), FieldError::Description),
            (|v| v.author = "a".repeat(51), FieldError::Author),
            (|v| v.contact = "nobody".to_owned(), FieldError::Contact),
            (|v| v.tags = vec!["t".repeat(21)], FieldError::Tags),
            (|v| v.source = "example.com".to_owned(), FieldError::Url),
            (
                |v| {
                    v.kind = WallpaperType::YouTube;
                    v.source = "https://example.com/watch?v=a".to_owned();
                },
                FieldError::YouTube,
            ),
            (
                |v| {
                    v.kind = WallpaperType::Application;
                    v.arguments = Some("a".repeat(251));
                },
                FieldError::Arguments,
            ),
        ];
        for (change, field) in cases {
            let mut view = url_view();
            change(&mut view);
            let stages = run_create(&view, &library);
            assert_eq!(
                stages,
                [CreateStageView::Failed(CreateFailure::Invalid(field))],
                "{field:?}: no stage but the refusal"
            );
            assert!(
                !library.exists(),
                "{field:?}: nothing was written, not even the library folder"
            );
        }
    }

    #[test]
    fn theme_ops_create_removes_the_staging_folder_on_failure() {
        let scratch = Scratch::new("create-failure");
        let library = scratch.path("Library");
        fs::create_dir_all(&library).expect("the library");

        // The service stops after the staging folder was made: the folder goes, nothing else is left.
        let calls = std::cell::Cell::new(0);
        let stopping = || {
            calls.set(calls.get() + 1);
            calls.get() > 1
        };
        let stages = run_create_until(&url_view(), &library, &stopping);
        assert_eq!(stages.first(), Some(&CreateStageView::Copying));
        assert_eq!(stages.last(), Some(&CreateStageView::Failed(CreateFailure::Library)));
        assert!(
            folders(&library).is_empty(),
            "no .tmp and no theme: {:?}",
            folders(&library)
        );

        // A library that cannot be a folder fails before anything is made.
        let blocked = scratch.path("blocked");
        fs::write(&blocked, b"a file").expect("a file in the way");
        assert_eq!(
            run_create(&url_view(), &blocked),
            [CreateStageView::Failed(CreateFailure::Library)]
        );

        // A staging folder a dead create left (it has the marker) is removed by the next create; one of the store or of an
        // import (no marker) stays.
        let dead = library.join("DeadCreateStagingFolder00.tmp");
        fs::create_dir_all(&dead).expect("a dead staging folder");
        fs::write(dead.join(CREATE_MARKER), b"").expect("its marker");
        fs::write(dead.join(DEFAULT_COVER_NAME), b"half").expect("half a theme");
        let other = library.join("StoreInstallStagingFolder.tmp");
        fs::create_dir_all(&other).expect("a staging folder of another job");
        let folder = created_folder(&run_create(&url_view(), &library));
        assert!(!dead.exists(), "the dead create's folder is gone");
        assert!(other.is_dir(), "another job's staging folder is untouched");
        assert!(library.join(folder).is_dir());
    }

    #[test]
    fn theme_ops_create_copies_a_picked_cover_and_preview_with_their_prefixes() {
        let scratch = Scratch::new("create-picks");
        let library = scratch.path("Library");
        let cover = scratch.path("Picked Cover.PNG");
        let preview = scratch.path("moving.gif");
        fs::write(&cover, b"cover bytes").expect("a cover");
        fs::write(&preview, b"preview bytes").expect("a preview");
        let mut view = url_view();
        view.thumbnail = Some(cover.to_string_lossy().into_owned());
        view.preview = Some(preview.to_string_lossy().into_owned());

        let folder = created_folder(&run_create(&view, &library));

        let theme = library.join(&folder);
        assert_eq!(
            fs::read(theme.join("t_Picked Cover.PNG")).expect("the cover"),
            b"cover bytes"
        );
        assert_eq!(
            fs::read(theme.join("p_moving.gif")).expect("the preview"),
            b"preview bytes"
        );
        assert!(!theme.join(DEFAULT_COVER_NAME).exists() && !theme.join(DEFAULT_PREVIEW_NAME).exists());
        let info = read_info(&theme).expect("the info");
        assert_eq!(info.thumbnail, "t_Picked Cover.PNG");
        assert_eq!(info.preview, "p_moving.gif");
        assert!(cover.is_file() && preview.is_file(), "the picked files are only copied");

        // A pick that is not a regular file with an accepted extension is refused before anything is written.
        let folder_named_like_a_cover = scratch.path("folder.png");
        fs::create_dir_all(&folder_named_like_a_cover).expect("a folder named like a cover");
        let wrong_extension = scratch.path("cover.bmp");
        fs::write(&wrong_extension, b"x").expect("a bmp");
        let other_library = scratch.path("Other");
        for (pick, is_cover) in [
            (folder_named_like_a_cover.to_string_lossy().into_owned(), true),
            (wrong_extension.to_string_lossy().into_owned(), true),
            (preview.to_string_lossy().into_owned(), true),
            (cover.to_string_lossy().into_owned(), false),
            ("relative/cover.png".to_owned(), true),
            (scratch.path("missing.png").to_string_lossy().into_owned(), true),
        ] {
            let mut view = url_view();
            if is_cover {
                view.thumbnail = Some(pick.clone());
            } else {
                view.preview = Some(pick.clone());
            }
            assert_eq!(
                run_create(&view, &other_library),
                [CreateStageView::Failed(CreateFailure::Access)],
                "{pick}"
            );
            assert!(!other_library.exists(), "{pick}: nothing was written");
        }

        // A link is never followed (skipped where this system forbids links).
        let linked = scratch.path("linked.png");
        if make_link(&scratch.path("folder.png"), &linked) {
            let mut view = url_view();
            view.thumbnail = Some(linked.to_string_lossy().into_owned());
            assert_eq!(
                run_create(&view, &other_library),
                [CreateStageView::Failed(CreateFailure::Access)]
            );
        }
    }

    #[test]
    fn theme_ops_two_creates_run_one_after_the_other_behind_earlier_jobs() {
        let scratch = Scratch::new("create-queue");
        let dirs = scene(&scratch, &["AbCdEfGhIjKlMnOpQrStUvWxY"]);
        let bin = Arc::new(FakeBin::new(&scratch, false));
        let answers = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&answers);
        let report: Arc<Report> = Arc::new(move |event, _| sink.lock().expect("the answers are writable").push(event));
        let worker = ThemeWorker::with_idle(bin as Arc<Bin>, report, Duration::from_millis(100));

        worker.delete("AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(), dirs.clone());
        worker.create(url_view(), dirs.library.clone());
        worker.create(url_view(), dirs.library.clone());

        wait_until("two creates end", || {
            answers
                .lock()
                .expect("the answers are readable")
                .iter()
                .filter(|event| matches!(event, PortalEvent::CreateProgress(CreateStageView::Done { .. })))
                .count()
                == 2
        });
        let seen = answers.lock().expect("the answers are readable").clone();
        assert!(
            matches!(seen[0], PortalEvent::ThemeDeleted { .. }),
            "the delete queued first answers first: {seen:?}"
        );
        let stage = |index: usize| match &seen[index] {
            PortalEvent::CreateProgress(stage) => stage.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(stage(1), CreateStageView::Copying);
        assert_eq!(stage(4), CreateStageView::Writing);
        assert!(matches!(stage(5), CreateStageView::Done { .. }));
        assert_eq!(
            stage(6),
            CreateStageView::Copying,
            "the second create starts after the first ended"
        );
        assert_eq!(folders(&dirs.library).len(), 2);
    }

    #[test]
    fn theme_ops_create_youtube_follows_is_youtube_all() {
        let scratch = Scratch::new("create-youtube");
        let library = scratch.path("Library");
        let youtube = |source: &str| {
            let mut view = url_view();
            view.kind = WallpaperType::YouTube;
            source.clone_into(&mut view.source);
            view
        };

        // Legacy: the C# dialog checked IsYouTubeAll only, so an address with no id in it is created (the Use gate of Phase 4
        // refuses to play it later, T-04-72).
        let folder = created_folder(&run_create(&youtube("https://www.youtube.com/watch?v="), &library));
        let info = read_info(&library.join(&folder)).expect("the info");
        assert_eq!(info.kind, WallpaperType::YouTube);
        assert_eq!(info.source, "https://www.youtube.com/watch?v=");
        assert!(
            check_selected(&library, &folder, &app_version(), &[WallpaperType::YouTube]).is_err(),
            "the Use gate refuses an address without an id"
        );

        // An address IsYouTubeAll refuses is Failed(Invalid(YouTube)) and nothing more is written.
        let before = folders(&library);
        for refused in [
            "https://example.com/watch?v=abc",
            "https://www.youtube.com/channel/abc",
            "youtube.com",
            "",
        ] {
            assert_eq!(
                run_create(&youtube(refused), &library),
                [CreateStageView::Failed(CreateFailure::Invalid(FieldError::YouTube))],
                "{refused:?}"
            );
        }
        assert_eq!(folders(&library), before, "nothing was written");
    }

    /// A GIF file of `frames` solid frames of `width` by `height`.
    fn write_gif(path: &Path, width: u32, height: u32, frames: u8) {
        use image::{
            Delay, Frame, Rgba, RgbaImage,
            codecs::gif::{GifEncoder, Repeat},
        };
        let mut bytes = Vec::new();
        {
            let mut encoder = GifEncoder::new_with_speed(&mut bytes, 10);
            encoder.set_repeat(Repeat::Infinite).expect("repeat");
            for index in 0..frames {
                let image = RgbaImage::from_pixel(width, height, Rgba([index * 40, 90, 200, 255]));
                encoder
                    .encode_frame(Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(100, 1)))
                    .expect("frame");
            }
        }
        fs::write(path, bytes).expect("the gif");
    }

    /// A valid Gif theme request for the GIF at `source`.
    fn gif_view(source: &Path) -> CreateThemeView {
        let mut view = url_view();
        view.kind = WallpaperType::Gif;
        view.source = source.to_string_lossy().into_owned();
        view
    }

    #[test]
    fn theme_ops_create_gif_copies_the_source_and_makes_cover_and_preview() {
        let scratch = Scratch::new("create-gif");
        let library = scratch.path("Library");
        let source = scratch.path("Moving Picture.GIF");
        write_gif(&source, 640, 480, 3);
        // The shell's picture: 8 by 4 pixels of one colour.
        let expected = source.clone();
        let shell = move |path: &Path| {
            assert_eq!(path, expected, "the shell is asked about the picked file");
            Some(Thumbnail {
                width: 8,
                height: 4,
                rgba: [20_u8, 120, 220, 255].repeat(32),
            })
        };

        let stages = run_create_with(&gif_view(&source), &library, &|| false, &shell);

        let folder = created_folder(&stages);
        let theme = library.join(&folder);
        assert_eq!(
            fs::read(theme.join("s_Moving Picture.GIF")).expect("the source copy"),
            fs::read(&source).expect("the source")
        );
        let cover = fs::read(theme.join("Thumbnail.jpg")).expect("the cover");
        assert_eq!(&cover[..3], &[0xFF, 0xD8, 0xFF], "a JPEG made from the shell's picture");
        assert_ne!(cover, DEFAULT_SHELL_COVER);
        let preview = fs::read(theme.join("Preview.gif")).expect("the preview");
        assert_eq!(&preview[..3], b"GIF");
        assert_ne!(preview, DEFAULT_PREVIEW, "a copy of the GIF, not the default");
        let info = read_info(&theme).expect("the info");
        assert_eq!(info.kind, WallpaperType::Gif);
        assert_eq!(info.source, "s_Moving Picture.GIF");
        assert_eq!(info.thumbnail, "Thumbnail.jpg");
        assert_eq!(info.preview, "Preview.gif");
        assert!(check_theme(&theme, &app_version()).is_ok(), "the library accepts it");
        assert!(!theme.join(CREATE_MARKER).exists());
        assert_eq!(folders(&library), [folder], "no .tmp is left");

        // A picked cover and preview win over the generated ones, with their prefixes.
        let (picked_cover, picked_preview) = (scratch.path("cover.png"), scratch.path("moving.gif"));
        fs::write(&picked_cover, b"cover bytes").expect("a cover");
        fs::write(&picked_preview, b"preview bytes").expect("a preview");
        let mut view = gif_view(&source);
        view.thumbnail = Some(picked_cover.to_string_lossy().into_owned());
        view.preview = Some(picked_preview.to_string_lossy().into_owned());
        let theme = library.join(created_folder(&run_create_with(&view, &library, &|| false, &shell)));
        let info = read_info(&theme).expect("the info");
        assert_eq!(
            (info.thumbnail.as_str(), info.preview.as_str()),
            ("t_cover.png", "p_moving.gif")
        );
        assert_eq!(fs::read(theme.join("t_cover.png")).expect("the cover"), b"cover bytes");
    }

    #[test]
    fn theme_ops_create_gif_without_shell_writes_the_default_cover() {
        let scratch = Scratch::new("create-gif-no-shell");
        let library = scratch.path("Library");
        let source = scratch.path("plain.gif");
        write_gif(&source, 100, 80, 2);

        let folder = created_folder(&run_create(&gif_view(&source), &library));

        let theme = library.join(folder);
        assert_eq!(
            fs::read(theme.join("Thumbnail.jpg")).expect("the cover"),
            DEFAULT_SHELL_COVER,
            "the legacy Default.jpg is the cover when the shell gives none"
        );
        // A GIF this small is copied as it is.
        assert_eq!(
            fs::read(theme.join("Preview.gif")).expect("the preview"),
            fs::read(&source).expect("the source")
        );

        // A file with the GIF extension that is no GIF is still a theme, with the default preview.
        let fake = scratch.path("fake.gif");
        fs::write(&fake, b"not a gif at all").expect("a fake");
        let theme = library.join(created_folder(&run_create(&gif_view(&fake), &library)));
        assert_eq!(
            fs::read(theme.join("Preview.gif")).expect("the preview"),
            DEFAULT_PREVIEW
        );

        // The source rule: an existing regular file with the GIF extension, nothing else, and nothing is written for a refusal.
        let before = folders(&library);
        let png = scratch.path("picture.png");
        fs::write(&png, b"png").expect("a png");
        for refused in [png, scratch.path("missing.gif"), scratch.0.clone()] {
            assert_eq!(
                run_create(&gif_view(&refused), &library),
                [CreateStageView::Failed(CreateFailure::Access)],
                "{refused:?}"
            );
        }
        let mut relative = gif_view(&source);
        relative.source = "plain.gif".to_owned();
        assert_eq!(
            run_create(&relative, &library),
            [CreateStageView::Failed(CreateFailure::Access)]
        );
        assert_eq!(folders(&library), before, "nothing was written");
    }

    /// A valid Video theme request for the file at `source`.
    fn video_view(source: &Path) -> CreateThemeView {
        let mut view = url_view();
        view.kind = WallpaperType::Video;
        view.source = source.to_string_lossy().into_owned();
        view
    }

    #[test]
    fn theme_ops_create_video_copies_the_source_and_falls_back_for_a_file_that_is_no_video() {
        let scratch = Scratch::new("create-video");
        let library = scratch.path("Library");
        // Any case of any of the thirteen extensions is a Video source; these bytes are no video, so the preview is the default.
        let source = scratch.path("My Clip.MPEG4");
        fs::write(&source, b"not a video").expect("a clip");
        let expected = source.clone();
        let shell = move |path: &Path| {
            assert_eq!(path, expected, "the shell is asked about the picked file");
            Some(Thumbnail {
                width: 8,
                height: 4,
                rgba: [200_u8, 20, 20, 255].repeat(32),
            })
        };

        let stages = run_create_with(&video_view(&source), &library, &|| false, &shell);

        let folder = created_folder(&stages);
        let theme = library.join(&folder);
        assert_eq!(
            fs::read(theme.join("s_My Clip.MPEG4")).expect("the source copy"),
            b"not a video"
        );
        let cover = fs::read(theme.join("Thumbnail.jpg")).expect("the cover");
        assert_eq!(&cover[..3], &[0xFF, 0xD8, 0xFF], "the shell's picture as a JPEG");
        assert_ne!(cover, DEFAULT_SHELL_COVER);
        assert_eq!(
            fs::read(theme.join("Preview.gif")).expect("the preview"),
            DEFAULT_PREVIEW,
            "a file that is no video gets the default preview and is still a theme"
        );
        let info = read_info(&theme).expect("the info");
        assert_eq!(info.kind, WallpaperType::Video);
        assert_eq!(info.source, "s_My Clip.MPEG4");
        assert!(check_theme(&theme, &app_version()).is_ok(), "the library accepts it");
        assert_eq!(folders(&library), [folder], "no .tmp is left");

        // Without a shell thumbnail the cover is the default picture; a picked preview wins over the generated one.
        let picked = scratch.path("moving.gif");
        fs::write(&picked, b"preview bytes").expect("a preview");
        let mut view = video_view(&source);
        view.preview = Some(picked.to_string_lossy().into_owned());
        let theme = library.join(created_folder(&run_create(&view, &library)));
        assert_eq!(
            fs::read(theme.join("Thumbnail.jpg")).expect("the cover"),
            DEFAULT_SHELL_COVER
        );
        assert_eq!(
            fs::read(theme.join("p_moving.gif")).expect("the preview"),
            b"preview bytes"
        );

        // The source rule: the video extensions only, an existing regular file, and nothing is written for a refusal.
        let before = folders(&library);
        let gif = scratch.path("picture.gif");
        fs::write(&gif, b"gif").expect("a gif");
        for refused in [gif, scratch.path("missing.mp4"), scratch.0.clone()] {
            assert_eq!(
                run_create(&video_view(&refused), &library),
                [CreateStageView::Failed(CreateFailure::Access)],
                "{refused:?}"
            );
        }
        assert_eq!(folders(&library), before, "nothing was written");
    }

    #[test]
    fn theme_ops_create_video_stopped_before_it_begins_makes_nothing() {
        let scratch = Scratch::new("create-video-cancel");
        let library = scratch.path("Library");
        let source = scratch.path("clip.mp4");
        fs::write(&source, b"x").expect("a clip");
        let events = Mutex::new(Vec::new());
        let report = |event: PortalEvent| events.lock().expect("writable").push(event);

        report(create_files(
            &video_view(&source),
            &library,
            &report,
            &|| false,
            &|_| None,
            &KnownFolders::default(),
            &AtomicBool::new(true),
        ));

        assert_eq!(
            events.into_inner().expect("readable"),
            [PortalEvent::CreateProgress(CreateStageView::Cancelled)]
        );
        assert!(!library.exists(), "not even the library folder is made");
    }

    /// A site folder of a Web theme: a page, a script, a nested picture and a link (when the system lets the test make one).
    fn web_site(scratch: &Scratch, name: &str) -> PathBuf {
        let site = scratch.path(name);
        fs::create_dir_all(site.join("assets")).expect("a site folder");
        fs::write(site.join("Index.HTML"), b"<html></html>").expect("a page");
        fs::write(site.join("app.js"), b"let a = 1;").expect("a script");
        fs::write(site.join("assets").join("img.png"), b"png").expect("a picture");
        site
    }

    /// A valid Web theme request for the page at `source`.
    fn web_view(source: &Path) -> CreateThemeView {
        let mut view = url_view();
        view.kind = WallpaperType::Web;
        view.source = source.to_string_lossy().into_owned();
        view
    }

    /// Runs a create with the folders of `known` refused by name and returns the stages it sent.
    fn run_create_known(view: &CreateThemeView, library: &Path, known: &KnownFolders) -> Vec<CreateStageView> {
        let events = Mutex::new(Vec::new());
        let report = |event: PortalEvent| {
            let PortalEvent::CreateProgress(stage) = event else {
                panic!("a create answers with CreateProgress only: {event:?}");
            };
            events.lock().expect("the events are writable").push(stage);
        };
        report(create_files(
            view,
            library,
            &report,
            &|| false,
            &|_| None,
            known,
            &AtomicBool::new(false),
        ));
        events.into_inner().expect("the events are readable")
    }

    #[test]
    fn theme_ops_create_web_copies_the_folder_flat_with_source_the_file_name() {
        let scratch = Scratch::new("create-web");
        let library = scratch.path("Library");
        let site = web_site(&scratch, "My Site");
        if !make_link(&scratch.path("Library"), &site.join("link")) {
            // A link needs a privilege on some systems; the rest of the test does not.
        }

        let stages = run_create(&web_view(&site.join("Index.HTML")), &library);

        let folder = created_folder(&stages);
        let theme = library.join(&folder);
        // The contents of the folder are at the theme's root, nested folders kept, the link left out.
        assert_eq!(fs::read(theme.join("Index.HTML")).expect("the page"), b"<html></html>");
        assert_eq!(fs::read(theme.join("app.js")).expect("the script"), b"let a = 1;");
        assert_eq!(
            fs::read(theme.join("assets").join("img.png")).expect("the picture"),
            b"png"
        );
        assert!(!theme.join("link").exists(), "a link is neither copied nor followed");
        assert!(
            !theme.join("My Site").exists(),
            "the folder itself is not a level of the theme"
        );
        assert_eq!(fs::read(theme.join("Thumbnail.jpg")).expect("the cover"), DEFAULT_COVER);
        assert_eq!(
            fs::read(theme.join("Preview.gif")).expect("the preview"),
            DEFAULT_PREVIEW
        );
        let info = read_info(&theme).expect("the info");
        assert_eq!(info.kind, WallpaperType::Web);
        assert_eq!(info.source, "Index.HTML", "the source is the picked file's name");
        assert_eq!(info.arguments, None);
        assert!(check_theme(&theme, &app_version()).is_ok(), "the library accepts it");
        assert_eq!(folders(&library), [folder], "no .tmp is left");
        assert_eq!(
            stages.first(),
            Some(&CreateStageView::Copying),
            "the stages start with the copy as for every type"
        );

        // A picked cover and preview win over the defaults; any case of the five extensions is a page.
        let picked = scratch.path("cover.png");
        fs::write(&picked, b"cover bytes").expect("a cover");
        for name in ["a.htm", "b.XML", "c.shtml", "d.XHTML"] {
            fs::write(site.join(name), b"x").expect("a page");
            let mut view = web_view(&site.join(name));
            view.thumbnail = Some(picked.to_string_lossy().into_owned());
            let theme = library.join(created_folder(&run_create(&view, &library)));
            assert_eq!(read_info(&theme).expect("the info").source, name);
            assert_eq!(read_info(&theme).expect("the info").thumbnail, "t_cover.png");
            assert_eq!(fs::read(theme.join("t_cover.png")).expect("the cover"), b"cover bytes");
        }

        // The source rule: a page extension, an existing regular file, and nothing is written for a refusal.
        let before = folders(&library);
        fs::write(site.join("script.js"), b"x").expect("a script");
        for refused in [site.join("script.js"), site.join("missing.html"), site.clone()] {
            assert_eq!(
                run_create(&web_view(&refused), &library),
                [CreateStageView::Failed(CreateFailure::Access)],
                "{refused:?}"
            );
        }
        assert_eq!(folders(&library), before, "nothing was written");
    }

    /// A valid Application theme request for the file at `source`.
    fn application_view(source: &Path) -> CreateThemeView {
        let mut view = url_view();
        view.kind = WallpaperType::Application;
        view.source = source.to_string_lossy().into_owned();
        view
    }

    #[test]
    fn theme_ops_create_application_copies_the_folder_and_keeps_the_arguments() {
        let scratch = Scratch::new("create-application");
        let library = scratch.path("Library");
        let folder = scratch.path("My Tool");
        fs::create_dir_all(folder.join("data")).expect("a program folder");
        // Placeholder files with the extensions: the create copies them and never starts one.
        fs::write(folder.join("Tool.EXE"), b"MZ placeholder").expect("a program");
        fs::write(folder.join("setup.msi"), b"msi placeholder").expect("an installer");
        fs::write(folder.join("data").join("config.ini"), b"[a]").expect("a data file");
        let mut view = application_view(&folder.join("Tool.EXE"));
        view.arguments = Some("--fullscreen --mute".to_owned());

        let stages = run_create(&view, &library);

        let theme = library.join(created_folder(&stages));
        assert_eq!(
            fs::read(theme.join("Tool.EXE")).expect("the program"),
            b"MZ placeholder"
        );
        assert_eq!(
            fs::read(theme.join("data").join("config.ini")).expect("the data"),
            b"[a]"
        );
        assert_eq!(fs::read(theme.join("Thumbnail.jpg")).expect("the cover"), DEFAULT_COVER);
        assert_eq!(
            fs::read(theme.join("Preview.gif")).expect("the preview"),
            DEFAULT_PREVIEW
        );
        let info = read_info(&theme).expect("the info");
        assert_eq!(info.kind, WallpaperType::Application);
        assert_eq!(info.source, "Tool.EXE", "the source is the picked file's name");
        assert_eq!(info.arguments.as_deref(), Some("--fullscreen --mute"));
        assert!(check_theme(&theme, &app_version()).is_ok(), "the library accepts it");

        // Empty arguments are no arguments; an installer is accepted as a source; the arguments of another type are dropped.
        for typed in [Some(String::new()), Some("   ".to_owned()), None] {
            let mut view = application_view(&folder.join("setup.msi"));
            view.arguments = typed;
            let theme = library.join(created_folder(&run_create(&view, &library)));
            let info = read_info(&theme).expect("the info");
            assert_eq!(info.arguments, None);
            assert_eq!(info.source, "setup.msi");
        }
        let mut web = web_view(&folder.join("data").join("page.html"));
        fs::write(folder.join("data").join("page.html"), b"x").expect("a page");
        web.arguments = Some("--not-for-a-page".to_owned());
        let theme = library.join(created_folder(&run_create(&web, &library)));
        assert_eq!(read_info(&theme).expect("the info").arguments, None);

        // A file of another extension is no program.
        let before = folders(&library);
        fs::write(folder.join("notes.txt"), b"x").expect("a text file");
        assert_eq!(
            run_create(&application_view(&folder.join("notes.txt")), &library),
            [CreateStageView::Failed(CreateFailure::Access)]
        );
        assert_eq!(folders(&library), before, "nothing was written");
    }

    #[test]
    fn theme_ops_create_refuses_a_guarded_folder_and_writes_nothing() {
        let scratch = Scratch::new("create-guard");
        let library = scratch.path("Library");
        let site = web_site(&scratch, "Desktop");
        let page = site.join("Index.HTML");
        // The folder of the page is listed as the Desktop: refused by name, before the library folder is even made.
        let known = KnownFolders {
            entries: vec![(site.clone(), KnownFolder::Desktop)],
            case_insensitive: true,
        };
        assert_eq!(
            run_create_known(&web_view(&page), &library, &known),
            [CreateStageView::Failed(CreateFailure::Guard(GuardRefusal::Desktop))]
        );
        assert!(!library.exists(), "nothing was written, not even the library folder");

        // An Application theme goes through the same guard.
        fs::write(site.join("Tool.exe"), b"x").expect("a program");
        assert_eq!(
            run_create_known(&application_view(&site.join("Tool.exe")), &library, &known),
            [CreateStageView::Failed(CreateFailure::Guard(GuardRefusal::Desktop))]
        );
        assert!(!library.exists(), "nothing was written, not even the library folder");

        // A page in a subfolder of a known folder is allowed.
        let nested = site.join("assets");
        fs::write(nested.join("deep.html"), b"x").expect("a page");
        let stages = run_create_known(&web_view(&nested.join("deep.html")), &library, &known);
        let folder = created_folder(&stages);
        assert!(library.join(folder).join("img.png").is_file());

        // A page whose folder is a drive root is refused as a drive, whatever the list holds.
        let root = scratch.0.ancestors().last().expect("a root").join("guard-probe.html");
        assert_eq!(
            run_create_known(&web_view(&root), &library, &KnownFolders::default()),
            [CreateStageView::Failed(CreateFailure::Access)],
            "the file does not exist, so the pick is refused before the folder is looked at"
        );
    }

    #[test]
    fn theme_ops_create_web_does_not_copy_the_library_into_itself() {
        let scratch = Scratch::new("create-web-inside");
        let site = web_site(&scratch, "Site");
        // The library lies inside the folder of the page: the theme's own staging folder must not be copied into itself.
        let library = site.join("Library");

        let stages = run_create(&web_view(&site.join("Index.HTML")), &library);

        let theme = library.join(created_folder(&stages));
        assert!(theme.join("app.js").is_file());
        assert!(!theme.join("Library").exists(), "the library is not part of the theme");
        assert_eq!(folders(&library).len(), 1, "no .tmp is left");
    }

    #[test]
    fn theme_ops_create_web_stopped_before_it_begins_makes_nothing() {
        let scratch = Scratch::new("create-web-cancel");
        let library = scratch.path("Library");
        let site = web_site(&scratch, "Site");
        let events = Mutex::new(Vec::new());
        let report = |event: PortalEvent| events.lock().expect("writable").push(event);

        report(create_files(
            &web_view(&site.join("Index.HTML")),
            &library,
            &report,
            &|| false,
            &|_| None,
            &KnownFolders::default(),
            &AtomicBool::new(true),
        ));

        assert_eq!(
            events.into_inner().expect("readable"),
            [PortalEvent::CreateProgress(CreateStageView::Cancelled)]
        );
        assert!(!library.exists(), "not even the library folder is made");
    }

    /// A worker whose answers are collected; `shell` gives the OS thumbnail.
    /// A worker whose answers the test collects. `name` names its own scratch folder: tests run in parallel in one
    /// process, and a shared folder would be removed under another test by `Scratch::new` and `Drop`.
    fn collecting_worker(name: &str) -> (ThemeWorker, Arc<Mutex<Vec<PortalEvent>>>, Scratch) {
        let scratch = Scratch::new(name);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let worker = ThemeWorker::new(
            Arc::new(FakeBin::new(&scratch, false)),
            Arc::new(move |event, _| sink.lock().expect("the events are writable").push(event)),
        );
        (worker, seen, scratch)
    }

    #[test]
    fn theme_ops_cancel_removes_the_staging_folder_and_reports_cancelled() {
        let scratch = Scratch::new("create-cancel");
        let library = scratch.path("Library");
        let source = scratch.path("moving.gif");
        write_gif(&source, 640, 480, 4);
        let view = gif_view(&source);

        // Stop Creating after the source was copied: the create stops between its steps and leaves nothing behind.
        let cancel = AtomicBool::new(false);
        let events = Mutex::new(Vec::new());
        let report = |event: PortalEvent| {
            let PortalEvent::CreateProgress(stage) = event else {
                panic!("a create answers with CreateProgress only: {event:?}");
            };
            if stage == CreateStageView::Preview {
                cancel.store(true, Ordering::Relaxed);
            }
            events.lock().expect("the events are writable").push(stage);
        };
        report(create_files(
            &view,
            &library,
            &report,
            &|| false,
            &|_| None,
            &KnownFolders::default(),
            &cancel,
        ));
        let stages = events.into_inner().expect("the events are readable");
        assert_eq!(
            stages,
            [
                CreateStageView::Copying,
                CreateStageView::Preview,
                CreateStageView::Cancelled
            ],
            "the create stops at the next step"
        );
        assert!(
            folders(&library).is_empty(),
            "no .tmp and no theme: {:?}",
            folders(&library)
        );

        // Stopped before it began (it waited behind another job): nothing is made, not even the staging folder.
        let waiting = AtomicBool::new(true);
        let events = Mutex::new(Vec::new());
        let report = |event: PortalEvent| events.lock().expect("writable").push(event);
        report(create_files(
            &view,
            &library,
            &report,
            &|| false,
            &|_| None,
            &KnownFolders::default(),
            &waiting,
        ));
        assert_eq!(
            events.into_inner().expect("readable"),
            [PortalEvent::CreateProgress(CreateStageView::Cancelled)]
        );
        assert!(folders(&library).is_empty());

        // Stopped inside the copy of a large source: the copy ends at its next piece and the folder goes.
        let large = scratch.path("large.gif");
        let mut bytes = fs::read(&source).expect("the gif");
        bytes.resize(COPY_CHUNK * 4, 0);
        fs::write(&large, bytes).expect("a large file");
        let target = scratch.path("copied.gif");
        assert!(matches!(
            copy_chunked(&large, &target, &AtomicBool::new(true)),
            Err(CopyError::Cancelled)
        ));
    }

    #[test]
    fn theme_ops_cancel_after_done_does_nothing() {
        let scratch = Scratch::new("create-cancel-late");
        let library = scratch.path("Library");
        let (worker, seen, _bin) = collecting_worker("create-worker");

        // No create runs: the request is ignored and the next create is not stopped by it.
        worker.cancel_create();
        worker.create(url_view(), library.clone());
        wait_until("the create ends", || {
            seen.lock()
                .expect("readable")
                .iter()
                .any(|event| matches!(event, PortalEvent::CreateProgress(CreateStageView::Done { .. })))
        });
        // The create finished: a late cancel changes nothing and answers nothing.
        let before = seen.lock().expect("readable").len();
        worker.cancel_create();
        thread::sleep(Duration::from_millis(100));
        assert_eq!(seen.lock().expect("readable").len(), before);
        assert!(
            !seen
                .lock()
                .expect("readable")
                .contains(&PortalEvent::CreateProgress(CreateStageView::Cancelled))
        );
        assert_eq!(folders(&library).len(), 1, "the created theme stays");
        worker.stop();
    }
    /// A theme folder of `kind` (the legacy number) whose description has every field the edit may touch, an unknown field and
    /// the fields it must leave alone. Returns the folder.
    fn theme_to_edit(library: &Path, name: &str, kind: u8) -> PathBuf {
        let dir = library.join(name);
        fs::create_dir_all(&dir).expect("the theme folder");
        let text = format!(
            "{{\r\n  \"AppVersion\": \"1.0.0.0\",\r\n  \"Version\": \"1.0.0.9\",\r\n  \"Title\": \"Old title\",\r\n  \"Thumbnail\": \"t.png\",\r\n  \"Preview\": \"p.gif\",\r\n  \"Description\": \"Old description\",\r\n  \"Author\": \"Old author\",\r\n  \"License\": \"MIT\",\r\n  \"Contact\": \"https://example.com/old\",\r\n  \"Type\": {kind},\r\n  \"Source\": \"index.html\",\r\n  \"Tags\": [\r\n    \"old\"\r\n  ],\r\n  \"Arguments\": \"--old\",\r\n  \"Localization\": null,\r\n  \"Unknown\": {{\"kept\": [1, 2]}}\r\n}}"
        );
        fs::write(dir.join(INFO_FILE), text).expect("the description");
        dir
    }

    fn edit_view() -> ThemeEditView {
        ThemeEditView {
            title: "New title".to_owned(),
            description: "New description".to_owned(),
            author: "New author".to_owned(),
            contact: "someone@example.com".to_owned(),
            tags: Some(vec!["one".to_owned(), "two".to_owned()]),
            arguments: Some("--new".to_owned()),
            localization: Some(std::collections::BTreeMap::from([(
                "TR".to_owned(),
                sucrose_core::theme::LocalizedText {
                    title: "Ba\u{15f}l\u{131}k".to_owned(),
                    description: "A\u{e7}\u{131}klama".to_owned(),
                },
            )])),
        }
    }

    #[test]
    fn theme_ops_save_replaces_the_texts_and_raises_the_version() {
        let scratch = Scratch::new("save-texts");
        let library = scratch.path("Library");
        let dir = theme_to_edit(&library, "SaveMe", 5);

        let outcome = save("SaveMe", &edit_view(), &library);
        assert_eq!(
            outcome,
            SaveOutcome::Saved {
                version: "1.0.1.0".to_owned()
            },
            "1.0.0.9 carries into the build"
        );
        let info = read_info(&dir).expect("the saved description reads");
        assert_eq!(info.title, "New title");
        assert_eq!(info.description, "New description");
        assert_eq!(info.author, "New author");
        assert_eq!(info.contact, "someone@example.com");
        assert_eq!(info.tags, Some(vec!["one".to_owned(), "two".to_owned()]));
        assert_eq!(info.arguments.as_deref(), Some("--new"));
        let turkish = info
            .localization
            .as_ref()
            .and_then(|map| map.get("TR"))
            .expect("a Turkish entry");
        assert_eq!(turkish.title, "Ba\u{15f}l\u{131}k");
        assert_eq!(info.version, LegacyVersion::new(1, 0, 1, 0));
        assert!(
            !dir.join("SucroseInfo.json.part").exists(),
            "the temporary file is renamed away"
        );

        // Saving twice raises the version twice (legacy), and empty tags, arguments and languages are null again.
        let mut again = edit_view();
        again.tags = None;
        again.arguments = None;
        again.localization = Some(std::collections::BTreeMap::new());
        assert_eq!(
            save("SaveMe", &again, &library),
            SaveOutcome::Saved {
                version: "1.0.1.1".to_owned()
            }
        );
        let info = read_info(&dir).expect("the second save reads");
        assert_eq!((info.tags, info.arguments, info.localization), (None, None, None));
        let text = fs::read_to_string(dir.join(INFO_FILE)).expect("the file");
        assert!(
            text.contains("\"Tags\": null") && text.contains("\"Localization\": null"),
            "{text}"
        );
        assert!(
            text.contains("\r\n") && !text.ends_with('\n'),
            "the legacy writer's line endings, no final newline"
        );
    }

    #[test]
    fn theme_ops_save_keeps_every_other_field() {
        let scratch = Scratch::new("save-keeps");
        let library = scratch.path("Library");
        let dir = theme_to_edit(&library, "KeepMe", 5);
        let before = read_info(&dir).expect("the description");

        assert!(matches!(
            save("KeepMe", &edit_view(), &library),
            SaveOutcome::Saved { .. }
        ));
        let after = read_info(&dir).expect("the saved description");
        assert_eq!(after.app_version, before.app_version);
        assert_eq!(after.kind, before.kind);
        assert_eq!(after.source, before.source);
        assert_eq!(after.thumbnail, before.thumbnail);
        assert_eq!(after.preview, before.preview);
        assert_eq!(after.license, before.license);
        assert_eq!(after.extra, before.extra, "a field this build does not know stays");
        assert!(after.extra.contains_key("Unknown"));

        // The arguments belong to an Application theme: a Web theme keeps its own, whatever the request says.
        let web = theme_to_edit(&library, "WebTheme", 2);
        assert!(matches!(
            save("WebTheme", &edit_view(), &library),
            SaveOutcome::Saved { .. }
        ));
        assert_eq!(
            read_info(&web).expect("the web theme").arguments.as_deref(),
            Some("--old")
        );

        // A field the rules refuse writes nothing and does not raise the version.
        let text = fs::read(dir.join(INFO_FILE)).expect("the file");
        for (change, expected) in [
            (
                Box::new(|e: &mut ThemeEditView| e.title.clear()) as Box<dyn Fn(&mut ThemeEditView)>,
                FieldError::Title,
            ),
            (Box::new(|e| e.description = "d".repeat(501)), FieldError::Description),
            (Box::new(|e| e.author.clear()), FieldError::Author),
            (Box::new(|e| e.contact = "nobody".to_owned()), FieldError::Contact),
            (Box::new(|e| e.tags = Some(vec!["a".to_owned(); 6])), FieldError::Tags),
            (Box::new(|e| e.arguments = Some("a".repeat(251))), FieldError::Arguments),
            (
                Box::new(|e| e.arguments = Some("   ".to_owned())),
                FieldError::Arguments,
            ),
            (
                Box::new(|e| {
                    e.localization = Some(std::collections::BTreeMap::from([(
                        "TR".to_owned(),
                        sucrose_core::theme::LocalizedText {
                            title: "only a title".to_owned(),
                            description: String::new(),
                        },
                    )]));
                }),
                FieldError::Description,
            ),
            (
                Box::new(|e| {
                    e.localization = Some(std::collections::BTreeMap::from([(
                        "xx".to_owned(),
                        sucrose_core::theme::LocalizedText {
                            title: "t".to_owned(),
                            description: "d".to_owned(),
                        },
                    )]));
                }),
                FieldError::Title,
            ),
        ] {
            let mut view = edit_view();
            change(&mut view);
            assert_eq!(save("KeepMe", &view, &library), SaveOutcome::Invalid(expected));
            assert_eq!(
                fs::read(dir.join(INFO_FILE)).expect("the file"),
                text,
                "{expected:?} writes nothing"
            );
        }
    }

    #[test]
    fn theme_ops_save_keeps_localization_entries_of_unknown_codes() {
        let scratch = Scratch::new("save-unknown-codes");
        let library = scratch.path("Library");
        let dir = theme_to_edit(&library, "Unknown", 5);
        // Entries under keys that are none of the 25 codes, one known language spelled in lower case and one in upper case.
        let entries = r#"{"XX":{"Title":"Ünknown \"title\"","Description":"Line one\nLine two"},"Klingon":{"Title":"tlhIngan","Description":"Hol"},"tlh":{"Title":"t","Description":"d"},"tr":{"Title":"Eski","Description":"Eski açıklama"},"DE":{"Title":"Regen","Description":"Ein Thema"}}"#;
        let path = dir.join(INFO_FILE);
        let text = fs::read_to_string(&path)
            .expect("the file")
            .replace("\"Localization\": null", &format!("\"Localization\": {entries}"));
        fs::write(&path, text).expect("the file with entries");
        let before: serde_json::Value = serde_json::from_str(entries).expect("the entries parse");

        // The dialog showed "tr" under TR and the person typed a new Turkish text and cleared German.
        let mut edit = edit_view();
        edit.localization = Some(std::collections::BTreeMap::from([(
            "TR".to_owned(),
            sucrose_core::theme::LocalizedText {
                title: "Yeni".to_owned(),
                description: "Yeni açıklama".to_owned(),
            },
        )]));
        assert!(matches!(save("Unknown", &edit, &library), SaveOutcome::Saved { .. }));
        let after: serde_json::Value = serde_json::from_str(
            fs::read_to_string(&path)
                .expect("the file")
                .trim_start_matches('\u{feff}'),
        )
        .expect("the saved file parses");
        let kept = &after["Localization"];
        for code in ["XX", "Klingon", "tlh"] {
            assert_eq!(kept[code], before[code], "{code} is left exactly as it was");
            assert_eq!(
                serde_json::to_string(&kept[code]).expect("encodes"),
                serde_json::to_string(&before[code]).expect("encodes"),
                "{code}: the same text, byte for byte"
            );
        }
        assert_eq!(kept["TR"]["Title"], "Yeni");
        assert!(
            kept.get("tr").is_none(),
            "the old spelling of a known code is replaced, not left as a duplicate"
        );
        assert!(kept.get("DE").is_none(), "a cleared known language is removed");
        assert_eq!(kept.as_object().map(serde_json::Map::len), Some(4));

        // With every known language cleared the unknown entries remain, so Localization is not null.
        let mut cleared = edit_view();
        cleared.localization = None;
        assert!(matches!(save("Unknown", &cleared, &library), SaveOutcome::Saved { .. }));
        let info = read_info(&dir).expect("the second save reads");
        let left: Vec<_> = info
            .localization
            .as_ref()
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default();
        assert_eq!(left, ["Klingon", "XX", "tlh"]);
        assert_eq!(
            info.localization
                .as_ref()
                .and_then(|map| map.get("XX"))
                .map(|text| text.description.as_str()),
            Some("Line one\nLine two")
        );
    }

    #[test]
    fn theme_ops_save_of_a_missing_theme_is_missing() {
        let scratch = Scratch::new("save-missing");
        let library = scratch.path("Library");
        fs::create_dir_all(library.join("Empty")).expect("a folder without a description");
        fs::create_dir_all(library.join("Broken")).expect("a folder with a broken description");
        fs::write(library.join("Broken").join(INFO_FILE), b"not json").expect("a broken description");
        fs::create_dir_all(library.join("Staging.tmp")).expect("a staging folder");

        assert_eq!(save("Gone", &edit_view(), &library), SaveOutcome::Missing, "no folder");
        assert_eq!(
            save("Empty", &edit_view(), &library),
            SaveOutcome::Missing,
            "no description"
        );
        assert_eq!(
            save("Broken", &edit_view(), &library),
            SaveOutcome::Failed,
            "a description that cannot be read"
        );
        for name in ["../Library", "a/b", "a\\b", "", ".", "..", "Staging.tmp", "C:", "Gone."] {
            assert_eq!(save(name, &edit_view(), &library), SaveOutcome::Missing, "{name:?}");
        }
        assert_eq!(
            fs::read(library.join("Broken").join(INFO_FILE)).expect("the file"),
            b"not json",
            "a file that cannot be read is left alone"
        );
        // A link to a theme is not a theme folder of the library: nothing is followed.
        let real = theme_to_edit(&scratch.path("Outside"), "Real", 5);
        if make_link(&real, &library.join("Link")) {
            assert_eq!(save("Link", &edit_view(), &library), SaveOutcome::Missing);
            assert_eq!(read_info(&real).expect("the real theme").title, "Old title");
        }
    }

    #[test]
    fn theme_ops_save_runs_on_the_worker_in_order_with_the_other_jobs() {
        let (worker, seen, scratch) = collecting_worker("save-worker");
        let library = scratch.path("Library");
        theme_to_edit(&library, "Queued", 5);

        worker.save("Queued".to_owned(), edit_view(), library.clone());
        worker.save("Queued".to_owned(), edit_view(), library.clone());
        worker.save("Gone".to_owned(), edit_view(), library);
        wait_until("three answers", || seen.lock().expect("readable").len() == 3);
        let answers = seen.lock().expect("readable").clone();
        let saved = |version: &str| PortalEvent::ThemeSaved {
            folder: "Queued".to_owned(),
            outcome: SaveOutcome::Saved {
                version: version.to_owned(),
            },
        };
        assert_eq!(
            answers,
            [
                saved("1.0.1.0"),
                saved("1.0.1.1"),
                PortalEvent::ThemeSaved {
                    folder: "Gone".to_owned(),
                    outcome: SaveOutcome::Missing
                }
            ]
        );
        worker.stop();
    }

    /// The files of `dir` and their sizes, by path relative to `dir`, sorted.
    fn tree(dir: &Path) -> Vec<(String, u64)> {
        fn walk(base: &Path, dir: &Path, into: &mut Vec<(String, u64)>) {
            for entry in fs::read_dir(dir).expect("the folder reads") {
                let entry = entry.expect("an entry");
                let path = entry.path();
                if path.is_dir() {
                    walk(base, &path, into);
                } else {
                    let name = path
                        .strip_prefix(base)
                        .expect("inside")
                        .to_string_lossy()
                        .replace('\\', "/");
                    into.push((name, fs::metadata(&path).expect("a file").len()));
                }
            }
        }
        let mut found = Vec::new();
        walk(dir, dir, &mut found);
        found.sort();
        found
    }

    /// A Web theme with a nested folder in `library`.
    fn theme_to_export(library: &Path, name: &str) -> PathBuf {
        let dir = theme_to_edit(library, name, 2);
        fs::write(dir.join("t.png"), vec![7u8; 3000]).expect("a cover");
        fs::write(dir.join("p.gif"), vec![3u8; 500]).expect("a preview");
        fs::write(dir.join("index.html"), b"<html></html>").expect("the page");
        fs::create_dir_all(dir.join("bin")).expect("a nested folder");
        fs::write(dir.join("bin").join("app.exe"), vec![1u8; 70_000]).expect("a nested file");
        dir
    }

    #[test]
    fn theme_ops_export_writes_a_zip_with_files_at_the_root() {
        let scratch = Scratch::new("export-writes");
        let library = scratch.path("Library");
        let dir = theme_to_export(&library, "Exported");
        fs::create_dir_all(scratch.path("Out")).expect("the destination folder");
        let destination = scratch.path("Out").join("Rain.zip");
        let text = destination.to_string_lossy().into_owned();

        assert_eq!(
            export("Exported", &text, &library),
            ExportOutcome::Exported { path: text.clone() }
        );
        assert_eq!(
            fs::read_dir(scratch.path("Out")).expect("reads").count(),
            1,
            "no .part file is left"
        );
        assert_eq!(
            validate_archive(&destination, &app_version(), &|_| false),
            CompatibilityType::Pass,
            "the legacy check accepts the archive"
        );
        // The files sit at the root of the archive: extracting gives back the folder's own tree.
        let back = scratch.path("Back");
        extract_theme(&destination, &back, &ExtractCaps::DEFAULT).expect("the archive extracts");
        assert_eq!(tree(&back), tree(&dir));
        assert!(back.join(INFO_FILE).is_file(), "SucroseInfo.json is at the root");

        // Exporting again to the same path replaces the file (the save dialog asked about it) and leaves nothing else.
        fs::write(&destination, b"old").expect("an old file");
        assert_eq!(
            export("Exported", &text, &library),
            ExportOutcome::Exported { path: text }
        );
        assert_eq!(
            validate_archive(&destination, &app_version(), &|_| false),
            CompatibilityType::Pass
        );
        assert_eq!(fs::read_dir(scratch.path("Out")).expect("reads").count(), 1);
    }

    #[test]
    fn theme_ops_export_refuses_a_premium_theme_and_a_relative_path() {
        let scratch = Scratch::new("export-refuses");
        let library = scratch.path("Library");
        let dir = theme_to_export(&library, "Premium");
        theme_to_export(&library, "Plain");
        fs::write(dir.join(PREMIUM_FILE), b"{}").expect("the premium mark");
        fs::create_dir_all(scratch.path("Out")).expect("the destination folder");
        let absolute = |name: &str| scratch.path("Out").join(name).to_string_lossy().into_owned();

        assert_eq!(export("Premium", &absolute("a.zip"), &library), ExportOutcome::Premium);
        assert!(
            !scratch.path("Out").join("a.zip").exists(),
            "a premium theme writes nothing"
        );

        // A path that is not absolute, a folder, a folder that is not there and the theme's own folder are refused.
        assert_eq!(export("Plain", "relative/b.zip", &library), ExportOutcome::Failed);
        assert_eq!(export("Plain", "b.zip", &library), ExportOutcome::Failed);
        assert_eq!(
            export("Plain", &scratch.path("Out").to_string_lossy(), &library),
            ExportOutcome::Failed,
            "a folder is no archive"
        );
        assert_eq!(
            export(
                "Plain",
                &scratch.path("Out").join("missing").join("c.zip").to_string_lossy(),
                &library
            ),
            ExportOutcome::Failed
        );
        let inside = library.join("Plain").join("self.zip").to_string_lossy().into_owned();
        assert_eq!(export("Plain", &inside, &library), ExportOutcome::Failed);
        assert!(!library.join("Plain").join("self.zip").exists());
        assert!(!library.join("Plain").join("self.zip.part").exists());
        assert_eq!(
            export("Plain", &"x".repeat(MAX_PATH_TEXT + 1), &library),
            ExportOutcome::Failed
        );
        // A name that is not a library folder and a folder that is gone.
        assert_eq!(export("..", &absolute("d.zip"), &library), ExportOutcome::Failed);
        assert_eq!(export("Nope", &absolute("d.zip"), &library), ExportOutcome::Failed);
        assert_eq!(export("Plain.tmp", &absolute("d.zip"), &library), ExportOutcome::Failed);
        assert_eq!(
            fs::read_dir(scratch.path("Out")).expect("reads").count(),
            0,
            "no refusal wrote a file"
        );
    }

    #[test]
    fn theme_ops_export_leaves_no_part_file_on_failure() {
        let scratch = Scratch::new("export-part");
        let library = scratch.path("Library");
        theme_to_export(&library, "Failing");
        // The archive's own name is taken by a folder that cannot be replaced by a file: the rename fails after the .part
        // file was written, and the partial file must go.
        let out = scratch.path("Out");
        fs::create_dir_all(out.join("Target.zip").join("keep")).expect("a folder in the way");
        let text = out.join("Target.zip").to_string_lossy().into_owned();
        // The folder check refuses it before anything is written.
        assert_eq!(export("Failing", &text, &library), ExportOutcome::Failed);
        assert_eq!(fs::read_dir(&out).expect("reads").count(), 1, "only the folder stays");

        // An unreadable source (a file the walk cannot open) fails in the middle of the archive: no .part file stays and no archive.
        let dir = library.join("Failing");
        fs::create_dir_all(dir.join("locked")).expect("a nested folder");
        let locked = dir.join("locked").join("data.bin");
        fs::write(&locked, b"data").expect("a file");
        let held = fs::OpenOptions::new().write(true).open(&locked).expect("held");
        let destination = out.join("Second.zip").to_string_lossy().into_owned();
        let outcome = export("Failing", &destination, &library);
        drop(held);
        // Where the OS lets another handle read the file the export succeeds; either way the folder has no .part file.
        match outcome {
            ExportOutcome::Exported { .. } => assert!(out.join("Second.zip").is_file()),
            other => {
                assert_eq!(other, ExportOutcome::Failed);
                assert!(!out.join("Second.zip").exists());
            }
        }
        assert!(!out.join("Second.zip.part").exists(), "no .part file stays");
    }

    #[test]
    fn theme_ops_export_runs_on_the_worker_in_order_with_the_other_jobs() {
        let (worker, seen, scratch) = collecting_worker("export-worker");
        let library = scratch.path("Library");
        theme_to_export(&library, "Queued");
        fs::create_dir_all(scratch.path("Out")).expect("the destination folder");
        let first = scratch.path("Out").join("one.zip").to_string_lossy().into_owned();
        let second = scratch.path("Out").join("two.zip").to_string_lossy().into_owned();

        worker.export("Queued".to_owned(), first.clone(), library.clone());
        worker.export("Gone".to_owned(), second, library.clone());
        worker.export("Queued".to_owned(), "relative.zip".to_owned(), library);
        wait_until("three answers", || seen.lock().expect("readable").len() == 3);
        let answers = seen.lock().expect("readable").clone();
        assert_eq!(
            answers,
            [
                PortalEvent::ExportResult {
                    folder: "Queued".to_owned(),
                    outcome: ExportOutcome::Exported { path: first }
                },
                PortalEvent::ExportResult {
                    folder: "Gone".to_owned(),
                    outcome: ExportOutcome::Failed
                },
                PortalEvent::ExportResult {
                    folder: "Queued".to_owned(),
                    outcome: ExportOutcome::Failed
                },
            ]
        );
        worker.stop();
    }

    /// What the fake store server did, in order.
    type Calls = Arc<Mutex<Vec<String>>>;

    /// A server that answers as it is told: `check` and `upload` are its answers, the archive is looked at while it is uploaded.
    struct FakeUploader {
        calls: Calls,
        check: Result<u16, UploadError>,
        upload: Result<u16, UploadError>,
        /// Whether the upload waits for Stop Upload (and then fails with a stop) instead of answering.
        hold: bool,
        /// Set when the upload starts.
        started: Arc<AtomicBool>,
        /// Whether the upload panics.
        panics: bool,
    }

    impl FakeUploader {
        fn answering(check: Result<u16, UploadError>, upload: Result<u16, UploadError>) -> (Self, Calls) {
            let calls = Calls::default();
            (
                Self {
                    calls: Arc::clone(&calls),
                    check,
                    upload,
                    hold: false,
                    started: Arc::new(AtomicBool::new(false)),
                    panics: false,
                },
                calls,
            )
        }

        fn accepting() -> (Self, Calls) {
            Self::answering(Ok(200), Ok(200))
        }
    }

    impl Uploader for FakeUploader {
        fn check(&self) -> Result<u16, UploadError> {
            self.calls.lock().expect("calls").push("check".to_owned());
            self.check.clone()
        }

        fn upload(
            &self,
            category: &str,
            file_name: &str,
            path: &Path,
            cancel: &AtomicBool,
            progress: Progress<'_>,
        ) -> Result<u16, UploadError> {
            let size = fs::metadata(path)
                .expect("the archive exists while it is uploaded")
                .len();
            let passes = validate_archive(path, &app_version(), &|_| false) == CompatibilityType::Pass;
            self.calls.lock().expect("calls").push(format!(
                "upload category={category} file={file_name} archive_ok={passes}"
            ));
            self.started.store(true, Ordering::SeqCst);
            assert!(!self.panics, "the fake server panics");
            for step in 1..=4 {
                if self.hold {
                    while !cancel.load(Ordering::SeqCst) {
                        thread::sleep(Duration::from_millis(5));
                    }
                }
                if cancel.load(Ordering::SeqCst) {
                    return Err(DownloadPostError::Http(HttpError::Cancelled));
                }
                progress(size * step / 4, Some(size));
            }
            self.upload.clone()
        }
    }

    /// Runs one publish and returns the stages it said.
    fn run_publish(
        library: &Path,
        folder: &str,
        temp: &Path,
        uploader: &dyn Uploader,
        cancel: &AtomicBool,
    ) -> Vec<PublishStageView> {
        let stages = Mutex::new(Vec::new());
        let end = publish(folder, "Anime", library, temp, uploader, cancel, &|stage| {
            stages.lock().expect("stages").push(stage);
        });
        let mut stages = stages.into_inner().expect("stages");
        stages.push(end);
        stages
    }

    /// Whether the temp folder holds no file. Windows lists a file that was deleted while a virus scanner still holds it until the
    /// scanner lets go, so the folder is looked at again for a few seconds before the answer is no.
    fn nothing_left(temp: &Path) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if fs::read_dir(temp).expect("the temp folder").next().is_none() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn theme_ops_publish_runs_the_legacy_steps_in_order() {
        let scratch = Scratch::new("publish-steps");
        let library = scratch.path("Library");
        theme_to_export(&library, "Rain");
        fs::create_dir_all(scratch.path("Temp")).expect("the temp folder");
        let (uploader, calls) = FakeUploader::accepting();

        let stages = run_publish(
            &library,
            "Rain",
            &scratch.path("Temp"),
            &uploader,
            &AtomicBool::new(false),
        );

        assert_eq!(
            stages,
            [
                PublishStageView::Preparing,
                PublishStageView::Checking,
                PublishStageView::Compressing,
                PublishStageView::Measuring,
                PublishStageView::Verifying,
                PublishStageView::Uploading { percent: 0 },
                PublishStageView::Uploading { percent: 25 },
                PublishStageView::Uploading { percent: 50 },
                PublishStageView::Uploading { percent: 75 },
                PublishStageView::Uploading { percent: 100 },
                PublishStageView::Done,
            ]
        );
        assert_eq!(
            *calls.lock().expect("calls"),
            [
                "check".to_owned(),
                "upload category=Anime file=Old title.zip archive_ok=true".to_owned()
            ],
            "the check comes before the upload, the archive passes the import's check and is named after the cleaned title"
        );
        assert!(nothing_left(&scratch.path("Temp")), "the temporary archive is deleted");
        assert!(library.join("Rain").join(INFO_FILE).is_file(), "the theme is untouched");
    }

    #[test]
    fn theme_ops_publish_refuses_store_and_premium_themes() {
        let scratch = Scratch::new("publish-blocked");
        let library = scratch.path("Library");
        fs::create_dir_all(scratch.path("Temp")).expect("the temp folder");
        let store = theme_to_export(&library, "FromStore");
        let premium = theme_to_export(&library, "FromPremium");
        let both = theme_to_export(&library, "Both");
        // The legacy marker is an empty file; the Rust one holds the store identity.
        fs::write(store.join(STORE_MARKER), b"").expect("a legacy marker");
        fs::write(both.join(STORE_MARKER), b"{\"Category\":\"Anime\"}").expect("a marker with content");
        for dir in [&premium, &both] {
            fs::write(dir.join(PREMIUM_FILE), b"{}").expect("the premium mark");
        }
        let (uploader, calls) = FakeUploader::accepting();

        for (folder, premium) in [("FromStore", false), ("FromPremium", true), ("Both", false)] {
            assert_eq!(
                run_publish(
                    &library,
                    folder,
                    &scratch.path("Temp"),
                    &uploader,
                    &AtomicBool::new(false)
                ),
                [PublishStageView::Blocked { premium }],
                "{folder}: the store mark is looked at first, as legacy"
            );
        }
        assert!(calls.lock().expect("calls").is_empty(), "the server was not asked");
        assert!(nothing_left(&scratch.path("Temp")));

        // A folder that is not a theme of the library, and a category the store cannot take, are failures that ask nothing.
        for folder in ["Missing", "..", "a/b"] {
            assert_eq!(
                run_publish(
                    &library,
                    folder,
                    &scratch.path("Temp"),
                    &uploader,
                    &AtomicBool::new(false)
                ),
                [PublishStageView::Failed { status: None }],
                "{folder}"
            );
        }
        theme_to_export(&library, "Plain");
        for category in ["", "a/b", &"c".repeat(101)] {
            let stages = Mutex::new(Vec::new());
            let end = publish(
                "Plain",
                category,
                &library,
                &scratch.path("Temp"),
                &uploader,
                &AtomicBool::new(false),
                &|stage| stages.lock().expect("stages").push(stage),
            );
            stages.lock().expect("stages").push(end);
            assert_eq!(
                *stages.lock().expect("stages"),
                [PublishStageView::Failed { status: None }],
                "category {category:?}"
            );
        }
        assert!(
            calls.lock().expect("calls").is_empty(),
            "the server was still not asked"
        );
    }

    #[test]
    fn theme_ops_publish_too_large_stops_before_the_upload() {
        let scratch = Scratch::new("publish-large");
        let library = scratch.path("Library");
        let dir = theme_to_export(&library, "Big");
        // Bytes that do not compress, so the archive is about as large as the file.
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let noise: Vec<u8> = (0..40_000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 24) as u8
            })
            .collect();
        fs::write(dir.join("noise.bin"), noise).expect("incompressible bytes");
        fs::create_dir_all(scratch.path("Temp")).expect("the temp folder");
        let (uploader, calls) = FakeUploader::accepting();
        let stages = Mutex::new(Vec::new());

        let end = publish_within(
            "Big",
            "Anime",
            &library,
            &scratch.path("Temp"),
            &uploader,
            &AtomicBool::new(false),
            20_000,
            &|stage| stages.lock().expect("stages").push(stage),
        );
        stages.lock().expect("stages").push(end);

        assert_eq!(
            *stages.lock().expect("stages"),
            [
                PublishStageView::Preparing,
                PublishStageView::Checking,
                PublishStageView::Compressing,
                PublishStageView::Measuring,
                PublishStageView::TooLarge
            ]
        );
        assert_eq!(
            *calls.lock().expect("calls"),
            ["check".to_owned()],
            "nothing was uploaded"
        );
        assert!(
            nothing_left(&scratch.path("Temp")),
            "the archive that was too large is deleted"
        );
        assert_eq!(UPLOAD_MAX_BYTES, 90 * 1024 * 1024, "the limit of the legacy dialog");
    }

    #[test]
    fn theme_ops_publish_deletes_the_temporary_archive_in_every_case() {
        let scratch = Scratch::new("publish-temp");
        let library = scratch.path("Library");
        theme_to_export(&library, "Rain");
        let old = theme_to_export(&library, "Old");
        let text = fs::read_to_string(old.join(INFO_FILE)).expect("the description");
        fs::write(
            old.join(INFO_FILE),
            text.replace("\"AppVersion\": \"1.0.0.0\"", "\"AppVersion\": \"99.0.0.0\""),
        )
        .expect("a theme made for a newer app");
        let temp = scratch.path("Temp");
        fs::create_dir_all(&temp).expect("the temp folder");
        let status = |code: u16| DownloadPostError::Http(HttpError::Status(code));
        let unreachable = || DownloadPostError::Http(HttpError::Unreachable("down".to_owned()));

        let cases: Vec<(&str, FakeUploader, PublishStageView)> = vec![
            ("done", FakeUploader::accepting().0, PublishStageView::Done),
            (
                "limit",
                FakeUploader::answering(Err(status(422)), Ok(200)).0,
                PublishStageView::LimitReached,
            ),
            (
                "offline at the check",
                FakeUploader::answering(Err(unreachable()), Ok(200)).0,
                PublishStageView::Offline,
            ),
            (
                "failed check",
                FakeUploader::answering(Err(DownloadPostError::NotSent("identity")), Ok(200)).0,
                PublishStageView::CheckFailed,
            ),
            (
                "an error status",
                FakeUploader::answering(Ok(200), Err(status(500))).0,
                PublishStageView::Failed { status: Some(500) },
            ),
            (
                "offline at the upload",
                FakeUploader::answering(Ok(200), Err(unreachable())).0,
                PublishStageView::Offline,
            ),
            (
                "an upload that was not sent",
                FakeUploader::answering(Ok(200), Err(DownloadPostError::NotSent("file"))).0,
                PublishStageView::Failed { status: None },
            ),
        ];
        for (name, uploader, end) in cases {
            let stages = run_publish(&library, "Rain", &temp, &uploader, &AtomicBool::new(false));
            assert_eq!(stages.last(), Some(&end), "{name}: {stages:?}");
            assert!(nothing_left(&temp), "{name}: the temporary archive is deleted");
        }

        // The archive of a theme made for a newer app does not pass the import's check: the end names the code.
        let (uploader, calls) = FakeUploader::accepting();
        let stages = run_publish(&library, "Old", &temp, &uploader, &AtomicBool::new(false));
        assert_eq!(
            stages.last(),
            Some(&PublishStageView::VerifyFailed(CompatibilityType::AppVersion)),
            "{stages:?}"
        );
        assert!(
            !calls
                .lock()
                .expect("calls")
                .iter()
                .any(|call| call.starts_with("upload"))
        );
        assert!(nothing_left(&temp), "a failed check deletes the archive");

        // A stop, before the work and inside the upload.
        let (uploader, _) = FakeUploader::accepting();
        let stages = run_publish(&library, "Rain", &temp, &uploader, &AtomicBool::new(true));
        assert_eq!(stages, [PublishStageView::Preparing, PublishStageView::Cancelled]);
        let cancel = AtomicBool::new(false);
        let stages = Mutex::new(Vec::new());
        let end = publish("Rain", "Anime", &library, &temp, &uploader, &cancel, &|stage| {
            if stage == (PublishStageView::Uploading { percent: 0 }) {
                cancel.store(true, Ordering::SeqCst);
            }
            stages.lock().expect("stages").push(stage);
        });
        stages.lock().expect("stages").push(end);
        assert_eq!(
            stages.lock().expect("stages").last(),
            Some(&PublishStageView::Cancelled)
        );
        assert!(nothing_left(&temp), "Stop Upload deletes the archive");

        // A name that is taken gets a suffix, and a panic deletes the archive as the stack unwinds.
        fs::write(temp.join("Old title.zip"), b"someone else's file").expect("a file of another program");
        let (mut panicking, _) = FakeUploader::accepting();
        panicking.panics = true;
        let result = catch_unwind(AssertUnwindSafe(|| {
            run_publish(&library, "Rain", &temp, &panicking, &AtomicBool::new(false))
        }));
        assert!(result.is_err(), "the fake server panicked");
        assert_eq!(
            fs::read(temp.join("Old title.zip")).expect("the other file"),
            b"someone else's file",
            "a file that was there is never overwritten"
        );
        assert_eq!(
            fs::read_dir(&temp).expect("temp").count(),
            1,
            "only the other file is left"
        );
    }

    #[test]
    fn a_publish_uses_the_installation_id_whatever_the_answer() {
        let scratch = Scratch::new("publish-identity");
        let library = scratch.path("Library");
        theme_to_export(&library, "Rain");
        let temp = scratch.path("Temp");
        fs::create_dir_all(&temp).expect("the temp folder");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let identities = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&identities);
        let worker = ThemeWorker::new(
            Arc::new(FakeBin::new(&scratch, false)),
            Arc::new(move |event, _| sink.lock().expect("the events are writable").push(event)),
        )
        .with_publisher(
            Box::new(move |_, identity| {
                recorded.lock().expect("identities").push(identity.to_owned());
                Box::new(FakeUploader::accepting().0)
            }),
            temp,
        );

        // The worker knows no consent answer: a publish is the person's own click (D-42) and goes with the ID it was given.
        let id = "4f2a9c1e-7b3d-4a68-8e15-0c9d2b7a6f31";
        worker.publish(
            "Rain".to_owned(),
            "Anime".to_owned(),
            library,
            String::new(),
            id.to_owned(),
        );
        wait_until("the publish to end", || {
            seen.lock().expect("readable").last() == Some(&PortalEvent::Publish(PublishStageView::Done))
        });

        assert_eq!(identities.lock().expect("identities").as_slice(), [id.to_owned()]);
        worker.stop();
    }

    #[test]
    fn theme_ops_publish_cancel_reports_cancelled() {
        let scratch = Scratch::new("publish-cancel");
        let library = scratch.path("Library");
        theme_to_export(&library, "Rain");
        let temp = scratch.path("Temp");
        fs::create_dir_all(&temp).expect("the temp folder");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let worker = ThemeWorker::new(
            Arc::new(FakeBin::new(&scratch, false)),
            Arc::new(move |event, _| sink.lock().expect("the events are writable").push(event)),
        )
        .with_publisher(
            Box::new(|_, _| {
                let (mut uploader, _) = FakeUploader::accepting();
                uploader.hold = true;
                Box::new(uploader)
            }),
            temp.clone(),
        );

        worker.publish(
            "Rain".to_owned(),
            "Anime".to_owned(),
            library,
            String::new(),
            String::new(),
        );
        wait_until("the upload to start", || {
            seen.lock()
                .expect("readable")
                .contains(&PortalEvent::Publish(PublishStageView::Uploading { percent: 0 }))
        });
        worker.cancel_publish();
        wait_until("the end", || {
            seen.lock().expect("readable").last() == Some(&PortalEvent::Publish(PublishStageView::Cancelled))
        });

        assert!(nothing_left(&temp), "Stop Upload deleted the archive");
        worker.stop();
    }

    #[test]
    fn theme_ops_a_second_publish_while_one_runs_is_refused() {
        let scratch = Scratch::new("publish-second");
        let library = scratch.path("Library");
        theme_to_export(&library, "Rain");
        let temp = scratch.path("Temp");
        fs::create_dir_all(&temp).expect("the temp folder");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let made = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&made);
        let worker = ThemeWorker::new(
            Arc::new(FakeBin::new(&scratch, false)),
            Arc::new(move |event, _| sink.lock().expect("the events are writable").push(event)),
        )
        .with_publisher(
            Box::new(move |_, _| {
                counted.fetch_add(1, Ordering::SeqCst);
                let (mut uploader, _) = FakeUploader::accepting();
                uploader.hold = true;
                Box::new(uploader)
            }),
            temp.clone(),
        );

        worker.publish(
            "Rain".to_owned(),
            "Anime".to_owned(),
            library.clone(),
            String::new(),
            String::new(),
        );
        // Refused while the first waits or runs: the same theme, or another one.
        worker.publish(
            "Rain".to_owned(),
            "Anime".to_owned(),
            library.clone(),
            String::new(),
            String::new(),
        );
        wait_until("the upload to start", || {
            seen.lock()
                .expect("readable")
                .contains(&PortalEvent::Publish(PublishStageView::Uploading { percent: 0 }))
        });
        worker.publish(
            "Other".to_owned(),
            "Sky".to_owned(),
            library.clone(),
            String::new(),
            String::new(),
        );
        worker.cancel_publish();
        wait_until("the end", || {
            seen.lock().expect("readable").last() == Some(&PortalEvent::Publish(PublishStageView::Cancelled))
        });
        wait_until("the worker to be free", || lock(&worker.shared).publishing.is_none());

        let events = seen.lock().expect("readable").clone();
        assert_eq!(
            events
                .iter()
                .filter(|event| **event == PortalEvent::Publish(PublishStageView::Preparing))
                .count(),
            1,
            "one publish ran: {events:?}"
        );
        assert_eq!(
            made.load(Ordering::SeqCst),
            1,
            "one server was made, for the first publish"
        );

        // After it ended, a publish is taken again.
        worker.publish(
            "Rain".to_owned(),
            "Anime".to_owned(),
            library,
            String::new(),
            String::new(),
        );
        wait_until("the second run", || made.load(Ordering::SeqCst) == 2);
        worker.cancel_publish();
        wait_until("the second end", || {
            seen.lock()
                .expect("readable")
                .iter()
                .filter(|event| **event == PortalEvent::Publish(PublishStageView::Cancelled))
                .count()
                == 2
        });
        worker.stop();
    }

    // ----- the busy state ends where the answer is delivered (SVC-08) -----

    /// The worker the report of a test asks: set once the worker exists (the report is made first).
    type Slot = Arc<std::sync::OnceLock<std::sync::Weak<ThemeWorker>>>;

    fn asked(slot: &Slot) -> Arc<ThemeWorker> {
        slot.get()
            .and_then(std::sync::Weak::upgrade)
            .expect("the worker exists")
    }

    /// One answer as the report of a test saw it: the event, whether it came with the job's hold (the job's last answer), and what
    /// the clear gate ([`ThemeWorker::busy`]) said once the hold was dropped.
    type Seen = Arc<Mutex<Vec<(PortalEvent, bool, bool)>>>;

    /// A request of the Portal a test sends to the worker.
    type Ask<'a> = Box<dyn Fn(&ThemeWorker) + 'a>;

    /// A report that plays the service's main loop: it handles each answer at once (drops the hold that came with it) and then
    /// takes the Portal's next request, a clear, which asks the worker whether it is busy. That happens on the worker thread while
    /// it is still inside `report`, so nothing the thread does after sending the answer can have run yet.
    fn handling(slot: &Slot, seen: &Seen) -> Arc<Report> {
        let (slot, seen) = (Arc::clone(slot), Arc::clone(seen));
        Arc::new(move |event, hold| {
            let last = hold.is_some();
            drop(hold);
            let busy = asked(&slot).busy();
            seen.lock().expect("the answers are writable").push((event, last, busy));
        })
    }

    #[test]
    fn theme_ops_a_portal_that_has_a_jobs_answer_is_not_told_busy_for_it() {
        let scratch = Scratch::new("answered-busy");
        let dirs = scene(&scratch, &["one"]);
        let library = scratch.path("Library");
        let slot: Slot = Arc::default();
        let seen: Seen = Arc::default();
        let worker = Arc::new(ThemeWorker::with_idle(
            Arc::new(FakeBin::new(&scratch, false)),
            handling(&slot, &seen),
            Duration::from_secs(30),
        ));
        slot.set(Arc::downgrade(&worker)).expect("the slot is set once");

        // One job at a time, as a Portal that waits for each answer: nothing else waits when a job's last answer comes.
        let missing = scratch.path("missing.zip").to_string_lossy().into_owned();
        let destination = scratch.path("out.zip").to_string_lossy().into_owned();
        let jobs: [Ask<'_>; 5] = [
            Box::new(|worker| worker.delete("one".to_owned(), dirs.clone())),
            Box::new(|worker| worker.import(vec![missing.clone()], library.clone())),
            Box::new(|worker| worker.create(url_view(), library.clone())),
            Box::new(|worker| worker.save("none".to_owned(), edit_view(), library.clone())),
            Box::new(|worker| worker.export("none".to_owned(), destination.clone(), library.clone())),
        ];
        for (index, job) in jobs.iter().enumerate() {
            job(&worker);
            wait_until("the job's last answer", || {
                seen.lock()
                    .expect("readable")
                    .iter()
                    .filter(|(_, last, _)| *last)
                    .count()
                    == index + 1
            });
        }
        worker.stop();

        let seen = seen.lock().expect("readable").clone();
        let lasts: Vec<&PortalEvent> = seen
            .iter()
            .filter(|(_, last, _)| *last)
            .map(|(event, _, _)| event)
            .collect();
        assert!(
            matches!(
                lasts.as_slice(),
                [
                    PortalEvent::ThemeDeleted { .. },
                    PortalEvent::ImportDone { .. },
                    PortalEvent::CreateProgress(CreateStageView::Done { .. }),
                    PortalEvent::ThemeSaved { .. },
                    PortalEvent::ExportResult { .. },
                ]
            ),
            "only each job's last answer carries its hold: {lasts:?}"
        );
        assert!(
            seen.iter()
                .any(|(event, last, _)| matches!(event, PortalEvent::ImportRow { .. }) && !last),
            "an import row is not a last answer: {seen:?}"
        );
        assert!(
            seen.iter().filter(|(_, last, _)| *last).all(|(_, _, busy)| !busy),
            "a clear right after a job's last answer is not Busy: {seen:?}"
        );
        assert!(
            seen.iter().filter(|(_, last, _)| !last).all(|(_, _, busy)| *busy),
            "a clear between a job's answers is Busy, the job still runs: {seen:?}"
        );
    }

    /// A clear the service takes before it has handled a job's last answer is still Busy (a created theme's Auto Start has not run
    /// yet): the job counts after the worker thread has ended, until the hold its answer carries is dropped.
    #[test]
    fn theme_ops_a_job_is_busy_until_the_service_has_handled_its_last_answer() {
        let scratch = Scratch::new("unhandled-busy");
        let dirs = scene(&scratch, &["one"]);
        let kept: Arc<Mutex<Vec<BusyHold>>> = Arc::default();
        let sink = Arc::clone(&kept);
        let worker = ThemeWorker::with_idle(
            Arc::new(FakeBin::new(&scratch, false)),
            Arc::new(move |_, hold| sink.lock().expect("the holds are writable").extend(hold)),
            Duration::from_millis(50),
        );

        worker.delete("one".to_owned(), dirs);
        assert!(worker.busy(), "busy from the moment it is queued");
        wait_until("the answer and the idle end", || {
            kept.lock().expect("readable").len() == 1 && !worker.is_running()
        });
        assert!(worker.busy(), "the service has not handled the answer yet");
        kept.lock().expect("readable").clear();
        assert!(!worker.busy(), "handled: the job no longer counts");
    }

    /// A Portal that has heard how a publish ended can publish again at once: the publish is no longer the one that runs when its
    /// last stage is sent.
    #[test]
    fn theme_ops_a_publish_is_taken_again_once_its_end_is_sent() {
        let scratch = Scratch::new("publish-again");
        let library = scratch.path("Library");
        theme_to_export(&library, "Rain");
        let temp = scratch.path("Temp");
        fs::create_dir_all(&temp).expect("the temp folder");
        let slot: Slot = Arc::default();
        let ends: Arc<Mutex<Vec<(PublishStageView, bool)>>> = Arc::default();
        let report: Arc<Report> = {
            let (slot, ends) = (Arc::clone(&slot), Arc::clone(&ends));
            Arc::new(move |event, hold| {
                if let (PortalEvent::Publish(stage), Some(hold)) = (event, hold) {
                    drop(hold);
                    let taken = lock(&asked(&slot).shared).publishing.is_none();
                    ends.lock().expect("the ends are writable").push((stage, taken));
                }
            })
        };
        let worker = Arc::new(
            ThemeWorker::with_idle(Arc::new(FakeBin::new(&scratch, false)), report, Duration::from_secs(30))
                .with_publisher(Box::new(|_, _| Box::new(FakeUploader::accepting().0)), temp),
        );
        slot.set(Arc::downgrade(&worker)).expect("the slot is set once");

        worker.publish(
            "Rain".to_owned(),
            "Anime".to_owned(),
            library,
            String::new(),
            String::new(),
        );
        wait_until("the end", || !ends.lock().expect("readable").is_empty());
        worker.stop();
        assert_eq!(
            *ends.lock().expect("readable"),
            [(PublishStageView::Done, true)],
            "the end is the last answer and a new publish would be taken"
        );
    }
}
