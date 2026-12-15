//! The install engine (SVC-04, D-04, D-09): verify the package, stage it beside the install, swap it in and roll back on any
//! failure, so the previous install keeps working.
//!
//! The engine reaches the OS only through [`InstallOs`] (the real one, [`RealOs`], is a thin layer over
//! `sucrose_platform::install` and std), so every test runs on a temp root with a fake and never touches a real install.

use std::{
    fmt,
    fs::{self, File},
    io::{self, BufWriter, Read, Seek, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use sucrose_platform::install as platform;
use sucrose_update::package::{MANIFEST_NAME, Package, PackageError, PackageManifest, sha256_of};

use crate::layout::{Layout, OLD_PREFIX, REQUIRED_FILES, STAGING_PREFIX};

/// How long the processes inside `App\` get to end on their own before they are terminated.
pub const STOP_WAIT: Duration = Duration::from_secs(10);
/// How long the new service must keep running before the previous program files are deleted.
pub const RUN_WINDOW: Duration = Duration::from_secs(5);
/// How often a rename that the OS refuses (a scanner or the shell holds a handle) is tried, with [`RENAME_PAUSE`] between.
const RENAME_TRIES: u32 = 5;
const RENAME_PAUSE: Duration = Duration::from_millis(200);

/// A step of the install, in the order it runs; the window of 05-88 shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The processes inside the App folder are ended.
    Closing,
    /// The package's files are written into the staging folder.
    Unpacking,
    /// The written files are read again and compared with the file list.
    Checking,
    /// The folders are swapped, the service started and the previous files deleted.
    Finishing,
}

impl fmt::Display for Stage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Closing => "closing",
            Self::Unpacking => "unpacking",
            Self::Checking => "checking",
            Self::Finishing => "finishing",
        })
    }
}

/// Why an install did not happen.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// Another setup holds the lock of this root.
    #[error("setup already running")]
    AlreadyRunning,
    /// The package does not list a program the install needs.
    #[error("the package does not list {0}")]
    MissingRequired(&'static str),
    /// The package is not what its list says.
    #[error(transparent)]
    Package(#[from] PackageError),
    /// A file or folder operation failed.
    #[error("{action}: {source}")]
    Io {
        /// What was being done.
        action: String,
        /// The OS error.
        #[source]
        source: io::Error,
    },
    /// The OS layer refused (the processes could not be listed or ended).
    #[error("{0}")]
    Os(String),
    /// The new service did not run; the previous install was put back.
    #[error("the install was rolled back: {0}")]
    RolledBack(String),
}

fn io_error(action: impl Into<String>) -> impl FnOnce(io::Error) -> InstallError {
    let action = action.into();
    move |source| InstallError::Io { action, source }
}

/// The OS calls of an install.
pub trait InstallOs {
    /// The ids of the processes whose program file lies inside `folder`, never the calling process.
    ///
    /// # Errors
    /// The process list cannot be read.
    fn processes_under(&self, folder: &Path) -> Result<Vec<u32>, String>;
    /// Ends the processes `pids`: they get [`STOP_WAIT`] to end on their own, then they are terminated.
    ///
    /// # Errors
    /// A process could not be ended.
    fn stop(&self, pids: &[u32]) -> Result<(), String>;
    /// Starts the service program `exe` and returns its process id.
    ///
    /// # Errors
    /// The program could not be started.
    fn start_service(&self, exe: &Path) -> Result<u32, String>;
    /// Waits up to `window` and answers whether the process `pid` is still running at the end of it (false at once when it ends).
    fn alive_after(&self, pid: u32, window: Duration) -> bool;
}

/// The real OS: processes by image path through `sucrose_platform::install`, the service started with std.
#[derive(Debug, Default)]
pub struct RealOs {
    children: Mutex<Vec<(u32, Child)>>,
}

impl RealOs {
    /// A layer with no service started yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl InstallOs for RealOs {
    fn processes_under(&self, folder: &Path) -> Result<Vec<u32>, String> {
        platform::processes_under(folder)
            .map(|list| list.into_iter().map(|process| process.pid).collect())
            .map_err(|error| error.to_string())
    }

    fn stop(&self, pids: &[u32]) -> Result<(), String> {
        let gone = platform::wait_gone(pids, STOP_WAIT).map_err(|error| error.to_string())?;
        if gone {
            return Ok(());
        }
        for pid in pids {
            // A process that ended meanwhile makes terminate fail; the wait below tells what is left.
            let _ = platform::terminate(*pid);
        }
        if platform::wait_gone(pids, Duration::from_secs(5)).map_err(|error| error.to_string())? {
            Ok(())
        } else {
            Err("a process inside the App folder did not end".to_owned())
        }
    }

    fn start_service(&self, exe: &Path) -> Result<u32, String> {
        let mut command = Command::new(exe);
        if let Some(folder) = exe.parent() {
            command.current_dir(folder);
        }
        let child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| error.to_string())?;
        let pid = child.id();
        if let Ok(mut children) = self.children.lock() {
            children.push((pid, child));
        }
        Ok(pid)
    }

    fn alive_after(&self, pid: u32, window: Duration) -> bool {
        let Ok(mut children) = self.children.lock() else {
            return false;
        };
        let Some(index) = children.iter().position(|(id, _)| *id == pid) else {
            return false;
        };
        let deadline = Instant::now() + window;
        loop {
            match children[index].1.try_wait() {
                Ok(None) => {}
                Ok(Some(_)) | Err(_) => return false,
            }
            if Instant::now() >= deadline {
                return true;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

/// What a finished install did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallReport {
    /// The version now installed.
    pub version: String,
    /// Whether program files were there before and have been replaced.
    pub replaced_previous: bool,
}

/// Installs the package into the layout: checks that it lists the four programs, locks the root, stages and verifies the files
/// beside the install, ends the processes inside `App\`, swaps the folders, starts the new service and, once it has run for
/// [`RUN_WINDOW`], deletes the previous files. A failure anywhere before the swap leaves the previous install untouched; one after it
/// puts the previous install back (D-09).
///
/// # Errors
/// [`InstallError::AlreadyRunning`] when another setup holds the lock (nothing was touched), [`InstallError::MissingRequired`] before
/// anything is created, [`InstallError::Package`] for a file that is not what the list says, [`InstallError::Io`] and
/// [`InstallError::Os`] for a failed folder or process call, [`InstallError::RolledBack`] when the new service did not run.
pub fn run_install<R: Read + Seek>(
    layout: &Layout,
    package: &mut Package<R>,
    os: &dyn InstallOs,
    progress: &mut dyn FnMut(Stage),
) -> Result<InstallReport, InstallError> {
    let manifest = package.manifest().clone();
    if let Some(missing) = REQUIRED_FILES
        .iter()
        .find(|required| !manifest.files.iter().any(|entry| entry.path == **required))
    {
        return Err(InstallError::MissingRequired(missing));
    }
    let root = layout.root();
    let root_was_empty = match fs::read_dir(root) {
        Ok(mut entries) => entries.next().is_none(),
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    };
    fs::create_dir_all(root).map_err(io_error("cannot create the install folder"))?;
    let lock = match lock_root(layout) {
        Ok(lock) => lock,
        Err(InstallError::AlreadyRunning) => {
            tracing::warn!("setup already running");
            return Err(InstallError::AlreadyRunning);
        }
        Err(error) => {
            clean_empty_root(layout, root_was_empty);
            return Err(error);
        }
    };
    let result = install_locked(layout, package, &manifest, os, progress);
    // The lock is released before the file is removed.
    drop(lock);
    if result.is_err() {
        clean_empty_root(layout, root_was_empty);
    }
    result
}

/// A failed install on a root that held nothing before removes the lock file and the root again.
fn clean_empty_root(layout: &Layout, root_was_empty: bool) {
    if root_was_empty {
        let _ = fs::remove_file(layout.lock_path());
        let _ = fs::remove_dir(layout.root());
    }
}

/// Creates (or opens) `Setup.lock` and locks it for the whole run; the lock goes with the file handle.
fn lock_root(layout: &Layout) -> Result<File, InstallError> {
    let file = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(layout.lock_path())
        .map_err(io_error("cannot open the lock file"))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(fs::TryLockError::WouldBlock) => Err(InstallError::AlreadyRunning),
        Err(fs::TryLockError::Error(source)) => Err(InstallError::Io {
            action: "cannot lock the lock file".to_owned(),
            source,
        }),
    }
}

fn enter(progress: &mut dyn FnMut(Stage), stage: Stage) {
    tracing::info!("setup stage={stage}");
    progress(stage);
}

fn install_locked<R: Read + Seek>(
    layout: &Layout,
    package: &mut Package<R>,
    manifest: &PackageManifest,
    os: &dyn InstallOs,
    progress: &mut dyn FnMut(Stage),
) -> Result<InstallReport, InstallError> {
    recover_leftovers(layout)?;
    let id = unique_id();
    let app = layout.app();
    let staging = layout.staging(&id);
    let old = layout.old(&id);

    enter(progress, Stage::Unpacking);
    if let Err(error) = unpack(package, manifest, &staging, progress) {
        remove_tree(&staging);
        return Err(error);
    }

    enter(progress, Stage::Closing);
    let had_app = app.is_dir();
    if had_app && let Err(error) = close_app(os, &app) {
        remove_tree(&staging);
        return Err(error);
    }

    enter(progress, Stage::Finishing);
    if had_app && let Err(error) = rename_retry(&app, &old) {
        remove_tree(&staging);
        return Err(io_error("cannot move the previous program files aside")(error));
    }
    if let Err(error) = rename_retry(&staging, &app) {
        if had_app {
            let _ = rename_retry(&old, &app);
        }
        remove_tree(&staging);
        return Err(io_error("cannot move the new program files into place")(error));
    }
    tracing::info!("setup swapped");

    if let Err(reason) = run_new_service(layout, os) {
        return Err(roll_back(layout, os, &id, had_app, &old, reason));
    }
    if had_app {
        remove_tree(&old);
    }
    tracing::info!("setup done version={}", manifest.version);
    Ok(InstallReport {
        version: manifest.version.clone(),
        replaced_previous: had_app,
    })
}

/// The path below `base` of a manifest path (already checked to be a plain relative path).
fn staged_path(base: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(base.to_path_buf(), |target, part| target.join(part))
}

fn count_files(dir: &Path) -> io::Result<usize> {
    let mut count = 0;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            count += count_files(&entry.path())?;
        } else {
            count += 1;
        }
    }
    Ok(count)
}

/// Writes every listed file into the new folder `staging` (each checked while it is copied), reads them all again against the list,
/// refuses a file that nobody listed and writes `files.json`.
fn unpack<R: Read + Seek>(
    package: &mut Package<R>,
    manifest: &PackageManifest,
    staging: &Path,
    progress: &mut dyn FnMut(Stage),
) -> Result<(), InstallError> {
    fs::create_dir(staging).map_err(io_error("cannot create the staging folder"))?;
    for entry in &manifest.files {
        let target = staged_path(staging, &entry.path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(io_error(format!("cannot create the folder of {}", entry.path)))?;
        }
        let file = File::create(&target).map_err(io_error(format!("cannot create {}", entry.path)))?;
        let mut writer = BufWriter::new(file);
        package.copy_file(&entry.path, &mut writer)?;
        writer
            .flush()
            .map_err(io_error(format!("cannot write {}", entry.path)))?;
    }
    enter(progress, Stage::Checking);
    for entry in &manifest.files {
        let mut file =
            File::open(staged_path(staging, &entry.path)).map_err(io_error(format!("cannot read {}", entry.path)))?;
        let (size, digest) = sha256_of(&mut file).map_err(io_error(format!("cannot read {}", entry.path)))?;
        if size != entry.size {
            return Err(PackageError::Size {
                path: entry.path.clone(),
                listed: entry.size,
                found: size,
            }
            .into());
        }
        if digest != entry.sha256 {
            return Err(PackageError::FileDigest(entry.path.clone()).into());
        }
    }
    let found = count_files(staging).map_err(io_error("cannot list the staging folder"))?;
    if found != manifest.files.len() {
        return Err(PackageError::Unlisted("a file in the staging folder".to_owned()).into());
    }
    fs::write(staging.join(MANIFEST_NAME), manifest.to_json()?).map_err(io_error("cannot write files.json"))?;
    tracing::info!("setup verified files={}", manifest.files.len());
    Ok(())
}

/// Ends the processes whose program file lies inside the App folder (and only those: never the C# folders beside it).
fn close_app(os: &dyn InstallOs, app: &Path) -> Result<(), InstallError> {
    let pids = os.processes_under(app).map_err(InstallError::Os)?;
    if pids.is_empty() {
        return Ok(());
    }
    tracing::info!("setup closing processes={}", pids.len());
    os.stop(&pids).map_err(InstallError::Os)
}

/// Starts the new service and watches it for [`RUN_WINDOW`]; the reason text when it does not run.
fn run_new_service(layout: &Layout, os: &dyn InstallOs) -> Result<(), String> {
    let pid = os
        .start_service(&layout.service_exe())
        .map_err(|error| format!("the new service did not start: {error}"))?;
    if os.alive_after(pid, RUN_WINDOW) {
        Ok(())
    } else {
        Err(format!("the new service ended within {} s", RUN_WINDOW.as_secs()))
    }
}

/// Puts the previous program files back after the swap: ends what the new files started, moves the new folder away and deletes it,
/// renames the previous folder back and starts its service.
fn roll_back(layout: &Layout, os: &dyn InstallOs, id: &str, had_app: bool, old: &Path, reason: String) -> InstallError {
    tracing::warn!("setup rolled back reason={reason}");
    let app = layout.app();
    match os.processes_under(&app) {
        Ok(pids) if !pids.is_empty() => {
            if let Err(error) = os.stop(&pids) {
                tracing::warn!(%error, "setup could not end the new service");
            }
        }
        Ok(_) => {}
        Err(error) => tracing::warn!(%error, "setup could not list the new service"),
    }
    let failed = layout.staging(id);
    let mut problem = None;
    match rename_retry(&app, &failed) {
        Err(error) => problem = Some(format!("the new program files could not be moved away: {error}")),
        Ok(()) => {
            remove_tree(&failed);
            if had_app {
                match rename_retry(old, &app) {
                    Err(error) => problem = Some(format!("the previous program files could not be put back: {error}")),
                    Ok(()) => {
                        if let Err(error) = os.start_service(&layout.service_exe()) {
                            tracing::warn!(%error, "setup could not start the previous service");
                        }
                    }
                }
            }
        }
    }
    InstallError::RolledBack(match problem {
        Some(problem) => format!("{reason}; {problem}"),
        None => reason,
    })
}

/// What a setup that was cut off can leave: staging folders are deleted; with no App folder the newest previous folder becomes App
/// again; with one, the previous folders are deleted.
fn recover_leftovers(layout: &Layout) -> Result<(), InstallError> {
    let entries = fs::read_dir(layout.root()).map_err(io_error("cannot read the install folder"))?;
    let mut previous = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(STAGING_PREFIX) {
            remove_tree(&entry.path());
        } else if name.starts_with(OLD_PREFIX) && entry.path().is_dir() {
            previous.push(entry.path());
        }
    }
    previous.sort();
    if !layout.app().exists()
        && let Some(newest) = previous.pop()
    {
        tracing::warn!("setup puts the previous program files back");
        rename_retry(&newest, &layout.app()).map_err(io_error("cannot put the previous program files back"))?;
    }
    for stale in previous {
        remove_tree(&stale);
    }
    Ok(())
}

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// The id of one run in the names of its folders: the process id, the clock and a counter.
fn unique_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    format!(
        "{}-{:x}-{:x}",
        std::process::id(),
        nanos & 0xffff_ffff_ffff,
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// `fs::rename`, tried a few times: a scanner or the shell may hold a handle for a moment.
fn rename_retry(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 1;
    loop {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error) if tries >= RENAME_TRIES => return Err(error),
            Err(_) => {
                tries += 1;
                thread::sleep(RENAME_PAUSE);
            }
        }
    }
}

fn remove_tree(path: &Path) {
    if let Err(error) = fs::remove_dir_all(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!(path = %path.display(), %error, "setup could not delete a folder");
    }
}
