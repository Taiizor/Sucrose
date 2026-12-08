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
    fs, io,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Component, Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use sucrose_core::{
    archive::{CompatibilityType, ExtractCaps, ExtractError, extract_theme, validate_archive},
    library::{check_theme, is_staging, scan},
    version::{LegacyVersion, app_version},
};
use sucrose_ipc::portal::{DeleteOutcome, ImportOutcome, MAX_PATH_TEXT, PortalEvent};
use sucrose_store::install::install_key;

use crate::{
    library_ops::Trash,
    service::properties::{PropertiesKind, copy_path},
};

/// How long the worker waits with an empty queue before it ends.
pub const IDLE_END: Duration = Duration::from_secs(30);

/// The most jobs that wait; a job beyond that is answered as failed at once.
const MAX_QUEUED: usize = 64;

/// The longest folder name the worker accepts, in bytes (the limit of a file name).
const MAX_FOLDER_NAME: usize = 255;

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
}

/// Where the worker's answers go (the service sends them to the Portal).
type Report = dyn Fn(PortalEvent) + Send + Sync;

/// The recycle bin as the worker uses it.
type Bin = dyn Trash + Send + Sync;

struct State {
    /// Whether a worker thread exists.
    running: bool,
    /// Whether the service is closing: the worker ends after its current job and drops the rest.
    stopping: bool,
    /// The jobs that wait for their turn, oldest first.
    queue: VecDeque<ThemeJob>,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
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
                }),
                wake: Condvar::new(),
            }),
            trash,
            report,
            idle,
        }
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
            (self.report)(PortalEvent::ThemeDeleted {
                folder,
                outcome: DeleteOutcome::Failed,
            });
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
                (self.report)(event);
            }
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
        }
        self.shared.wake.notify_all();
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
        let idle = self.idle;
        let spawned = thread::Builder::new()
            .name("theme".to_owned())
            .spawn(move || run(&shared, &*trash, &*report, idle));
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

/// Marks the worker as gone when its thread panics, so the next job starts a new one. A normal end marks it itself, in the
/// locked step that decides to end (a new worker may already run by the time this thread has finished).
struct PanicMark<'a>(&'a Shared);

impl Drop for PanicMark<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            lock(self.0).running = false;
        }
    }
}

/// Waits for the next job; ends (and marks the worker as gone, in the same locked step) after `idle` without one.
fn next_job(shared: &Shared, idle: Duration) -> Option<ThemeJob> {
    let mut state = lock(shared);
    let mut deadline = None;
    loop {
        if state.stopping {
            state.running = false;
            return None;
        }
        if let Some(job) = state.queue.pop_front() {
            return Some(job);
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

fn run(shared: &Shared, trash: &Bin, report: &Report, idle: Duration) {
    let _panic_mark = PanicMark(shared);
    tracing::info!("theme worker started");
    while let Some(job) = next_job(shared, idle) {
        match job {
            ThemeJob::Delete { folder, dirs } => {
                // A panic in one delete answers failed and does not end the worker or leave the Portal waiting.
                let outcome = catch_unwind(AssertUnwindSafe(|| delete(&folder, &dirs, trash))).unwrap_or_else(|_| {
                    tracing::error!(%folder, "theme delete failed, the delete panicked");
                    DeleteOutcome::Failed
                });
                report(PortalEvent::ThemeDeleted { folder, outcome });
            }
            ThemeJob::Import { paths, library } => {
                let stopping = || lock(shared).stopping;
                import_files(&paths, &library, report, &stopping, &ExtractCaps::DEFAULT);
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
/// ended, and the run ends with [`PortalEvent::ImportDone`]. `stopping` is asked between files; a service that is closing ends
/// the run without the summary. A panic in one file is that file's `UnforeseenConsequences`.
fn import_files(
    paths: &[String],
    library: &Path,
    report: &dyn Fn(PortalEvent),
    stopping: &dyn Fn() -> bool,
    caps: &ExtractCaps,
) {
    let total = row_count(paths.len());
    let app = app_version();
    let mut imported = 0_u32;
    for (index, path) in paths.iter().enumerate() {
        if stopping() {
            return;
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
    report(PortalEvent::ImportDone { imported, total });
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

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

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
        let report: Arc<Report> = Arc::new(move |event| {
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
        import_files(paths, library, &report, &|| false, &ExtractCaps::DEFAULT);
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

        import_files(&[good], &library, &report, &|| true, &ExtractCaps::DEFAULT);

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
            Arc::new(move |event| events.lock().expect("the events are writable").push(event))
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
}
