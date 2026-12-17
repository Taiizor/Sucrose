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
        mpsc,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use sucrose_ipc::{
    portal::{Launch, LaunchReply},
    protocol::ToService,
};
use sucrose_platform::{
    Arch, ElevateError, ElevatedVerb,
    autostart::SCHEDULER_TASK,
    install::{self as platform, InstallFolders, UninstallValues},
};
use sucrose_update::package::{MANIFEST_NAME, Package, PackageError, PackageManifest, sha256_of};

use crate::{
    layout::{Layout, OLD_PREFIX, REQUIRED_FILES, STAGING_PREFIX},
    migrate,
    prereq::{self, RuntimeCheck, RuntimeError, SystemRuntime},
    shell, startup,
};

/// How long the processes inside `App\` get to end on their own before they are terminated.
pub const STOP_WAIT: Duration = Duration::from_secs(10);
/// How long the setup waits for the running service's answer to its close request.
pub const CLOSE_REPLY_WAIT: Duration = Duration::from_secs(5);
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
    /// The Microsoft Visual C++ Runtime is installed because it is missing or too old (only then; before anything is closed or swapped).
    InstallingRuntime,
    /// The folders are swapped, the service started and the previous files deleted.
    Finishing,
    /// The C# program folders are renamed aside in the same swap (only when an install of the C# app is there).
    ReplacingClassic,
    /// The startup entry of the C# app is moved to the Rust app (only when a C# entry is there).
    MovingStartup,
    /// The shortcuts and the Apps and features entry are written.
    Shortcuts,
}

impl fmt::Display for Stage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Closing => "closing",
            Self::Unpacking => "unpacking",
            Self::Checking => "checking",
            Self::InstallingRuntime => "installing-runtime",
            Self::Finishing => "finishing",
            Self::ReplacingClassic => "replacing-classic",
            Self::MovingStartup => "moving-startup",
            Self::Shortcuts => "shortcuts",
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
    /// The prompt that lets the setup remove the classic Sucrose from a Windows sign-in setting was refused; the install was put back.
    #[error("setup needs permission to remove the classic Sucrose from a Windows sign-in setting")]
    PermissionRefused,
    /// A startup entry of the C# app could not be read, so nothing was changed (the entry is named: priority, task or run).
    #[error("the classic startup entry {0} cannot be read")]
    StartupUnreadable(&'static str),
    /// Windows did not allow the Microsoft Visual C++ Runtime installer to run; nothing was changed.
    #[error("setup needs permission to install the Microsoft Visual C++ Runtime")]
    RuntimeRefused,
    /// The Microsoft Visual C++ Runtime could not be installed (download, signature, installer or the check afterwards); nothing was changed.
    #[error("the Microsoft Visual C++ Runtime could not be installed: {0}")]
    RuntimeFailed(String),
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
    /// Asks the running service to close every Sucrose application, as the legacy Bundle closed Sucrose before it replaced it. The
    /// answer does not decide anything: the stop that follows does.
    ///
    /// # Errors
    /// The service could not be reached, did not answer in time or refused (a library move is under way).
    fn ask_sucrose_to_close(&self) -> Result<(), String>;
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
    /// Whether the Winlogon `Userinit` value holds the C# Launcher `launcher` (read without elevation).
    ///
    /// # Errors
    /// The value cannot be read: whether the token is there is not known.
    fn legacy_priority_exists(&self, launcher: &Path) -> Result<bool, String>;
    /// Whether the scheduled task `\Sucrose\Autorun for Sucrose` of the C# app exists.
    ///
    /// # Errors
    /// The Task Scheduler cannot be asked.
    fn legacy_task_exists(&self) -> Result<bool, String>;
    /// Whether the Run value `Sucrose` of the C# app exists.
    ///
    /// # Errors
    /// The registry cannot be read.
    fn legacy_run_value_exists(&self) -> Result<bool, String>;
    /// Deletes the Run value `Sucrose` of the C# app (and its Task Manager flag).
    ///
    /// # Errors
    /// The registry refused.
    fn remove_legacy_run_value(&self) -> Result<(), String>;
    /// Deletes the scheduled task of the C# app.
    ///
    /// # Errors
    /// The Task Scheduler refused.
    fn remove_legacy_task(&self) -> Result<(), String>;
    /// Writes the Run value `Sucrose.Service` for the service program `exe`.
    ///
    /// # Errors
    /// The registry refused.
    fn enable_run_value(&self, exe: &Path) -> Result<(), String>;
    /// Writes the scheduled task `\Sucrose\Sucrose.Service` for the service program `exe`.
    ///
    /// # Errors
    /// The Task Scheduler refused.
    fn enable_task(&self, exe: &Path) -> Result<(), String>;
    /// Runs the elevated helper `helper` with the verb that replaces the C# Launcher token of the `Userinit` value by Sucrose's own:
    /// the one UAC prompt of a migration.
    ///
    /// # Errors
    /// [`ElevateError::UacRefused`] when the prompt is refused; the other errors when the helper did not do its work.
    fn replace_legacy_priority(&self, helper: &Path) -> Result<(), ElevateError>;
    /// Whether the lock screen is on: the production credential provider is registered (read without elevation, nothing is written).
    fn lock_screen_registered(&self) -> bool;
    /// The SHA-256 (lower-case hex) of the installed `%ProgramFiles%\Sucrose\LockScreen\sucrose_lockscreen.dll`, none when there is no
    /// such file (read without elevation).
    fn installed_lock_dll_sha256(&self) -> Option<String>;
    /// Runs the elevated helper `helper` with the verb that replaces the installed lock screen DLL by the one beside the helper: the one
    /// UAC prompt of an update that changed the DLL (D-17).
    ///
    /// # Errors
    /// [`ElevateError::UacRefused`] when the prompt is refused; the other errors when the helper did not do its work.
    fn refresh_lock_screen(&self, helper: &Path) -> Result<(), ElevateError>;
    /// Deletes the GPU-preference values whose names lie inside `folder` and returns their names.
    ///
    /// # Errors
    /// The registry refused.
    fn remove_gpu_values_under(&self, folder: &Path) -> Result<Vec<String>, String>;
    /// The Desktop and Programs folders.
    ///
    /// # Errors
    /// The OS names no such folder.
    fn shell_folders(&self) -> Result<InstallFolders, String>;
    /// Makes the shortcut file `link` that starts `target` and shows the icon of `icon`.
    ///
    /// # Errors
    /// The shortcut could not be written.
    fn create_shortcut(&self, link: &Path, target: &Path, icon: &Path) -> Result<(), String>;
    /// Writes the Apps and features entry.
    ///
    /// # Errors
    /// The registry refused.
    fn write_uninstall_entry(&self, values: &UninstallValues) -> Result<(), String>;
    /// The OS side of the runtime stage; the default offers none, so the stage is skipped (a layer that has to install the runtime,
    /// like [`RealOs`], answers its own).
    fn runtime(&self) -> Option<&dyn RuntimeCheck> {
        None
    }
}

/// The real OS: processes by image path through `sucrose_platform::install`, the service started with std.
#[derive(Debug, Default)]
pub struct RealOs {
    children: Mutex<Vec<(u32, Child)>>,
    runtime: SystemRuntime,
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

    fn ask_sucrose_to_close(&self) -> Result<(), String> {
        let endpoint = sucrose_ipc::service_endpoint().map_err(|error| error.to_string())?;
        ask_service_to_close(&endpoint.name, CLOSE_REPLY_WAIT)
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

    fn legacy_priority_exists(&self, launcher: &Path) -> Result<bool, String> {
        sucrose_platform::userinit_exists(launcher).map_err(|error| error.to_string())
    }

    fn legacy_task_exists(&self) -> Result<bool, String> {
        platform::legacy_scheduler_task_exists().map_err(|error| error.to_string())
    }

    fn legacy_run_value_exists(&self) -> Result<bool, String> {
        platform::legacy_run_value_exists().map_err(|error| error.to_string())
    }

    fn remove_legacy_run_value(&self) -> Result<(), String> {
        platform::remove_legacy_run_value().map_err(|error| error.to_string())
    }

    fn remove_legacy_task(&self) -> Result<(), String> {
        platform::remove_legacy_scheduler_task().map_err(|error| error.to_string())
    }

    fn enable_run_value(&self, exe: &Path) -> Result<(), String> {
        sucrose_platform::enable_autostart(exe).map_err(|error| error.to_string())
    }

    fn enable_task(&self, exe: &Path) -> Result<(), String> {
        sucrose_platform::enable_scheduler_task(SCHEDULER_TASK, exe).map_err(|error| error.to_string())
    }

    fn replace_legacy_priority(&self, helper: &Path) -> Result<(), ElevateError> {
        sucrose_platform::run_elevated_at(helper, ElevatedVerb::UserinitReplaceLegacy)
    }

    fn lock_screen_registered(&self) -> bool {
        sucrose_platform::lock_screen::provider_registered()
    }

    fn installed_lock_dll_sha256(&self) -> Option<String> {
        sucrose_platform::lock_screen::read_installed().dll_sha256
    }

    fn refresh_lock_screen(&self, helper: &Path) -> Result<(), ElevateError> {
        sucrose_platform::run_elevated_at(helper, ElevatedVerb::LockRefresh)
    }

    fn remove_gpu_values_under(&self, folder: &Path) -> Result<Vec<String>, String> {
        platform::remove_gpu_preferences_under(folder).map_err(|error| error.to_string())
    }

    fn shell_folders(&self) -> Result<InstallFolders, String> {
        platform::install_folders().map_err(|error| error.to_string())
    }

    fn create_shortcut(&self, link: &Path, target: &Path, icon: &Path) -> Result<(), String> {
        platform::create_shortcut(link, target, icon).map_err(|error| error.to_string())
    }

    fn write_uninstall_entry(&self, values: &UninstallValues) -> Result<(), String> {
        platform::write_uninstall_entry(values).map_err(|error| error.to_string())
    }

    fn runtime(&self) -> Option<&dyn RuntimeCheck> {
        Some(&self.runtime)
    }
}

/// What a finished install did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallReport {
    /// The version now installed.
    pub version: String,
    /// Whether program files were there before and have been replaced.
    pub replaced_previous: bool,
    /// What went wrong after the install was done and working (a shortcut or the Apps and features entry that could not be
    /// written); the install is not rolled back for it and a later run writes them again.
    pub warnings: Vec<String>,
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
    // No stage is reported before this lock is held: the setup window reads a first stage as this setup holding the lock
    // (RunTracker::wait_quiet, quick 261216-mox).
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
    // The C# startup entries are read before anything is stopped, renamed or written: a read that cannot tell ends the install here.
    let legacy = startup::detect_legacy_entry(os, layout)?;
    let id = unique_id();
    let app = layout.app();
    let staging = layout.staging(&id);
    let old = layout.old(&id);

    enter(progress, Stage::Unpacking);
    if let Err(error) = unpack(package, manifest, &staging, progress) {
        remove_tree(&staging);
        return Err(error);
    }

    // The runtime the programs import comes before anything is closed or swapped: a failure here leaves the install as it was.
    if let Some(check) = os.runtime() {
        let arch = prereq::arch_of(&manifest.arch).unwrap_or_else(Arch::current);
        let work = layout.staging(&format!("runtime-{id}"));
        let ensured = prereq::ensure_runtime(arch, check, &work, &mut || enter(progress, Stage::InstallingRuntime));
        if let Err(error) = ensured {
            remove_tree(&staging);
            return Err(match error {
                RuntimeError::Refused => InstallError::RuntimeRefused,
                RuntimeError::Failed(reason) => InstallError::RuntimeFailed(reason),
            });
        }
    }

    enter(progress, Stage::Closing);
    let had_app = app.is_dir();
    let classic = migrate::classic_folders_present(layout.root());
    if had_app && let Err(error) = close_app(os, &app) {
        remove_tree(&staging);
        return Err(error);
    }
    if let Err(error) = migrate::stop_classic(os, layout.root(), &classic) {
        remove_tree(&staging);
        return Err(error);
    }

    if !classic.is_empty() {
        enter(progress, Stage::ReplacingClassic);
        tracing::info!("setup classic folders={}", classic.len());
        if let Err(error) = migrate::swap_classic(layout.root(), &classic, &id) {
            remove_tree(&staging);
            return Err(io_error("cannot move the classic program folders aside")(error));
        }
    }

    enter(progress, Stage::Finishing);
    if had_app && let Err(error) = rename_retry(&app, &old) {
        let _ = migrate::restore_classic(layout.root(), &classic, &id);
        remove_tree(&staging);
        return Err(io_error("cannot move the previous program files aside")(error));
    }
    if let Err(error) = rename_retry(&staging, &app) {
        if had_app {
            let _ = rename_retry(&old, &app);
        }
        let _ = migrate::restore_classic(layout.root(), &classic, &id);
        remove_tree(&staging);
        return Err(io_error("cannot move the new program files into place")(error));
    }
    tracing::info!("setup swapped");

    let undo = Undo {
        layout,
        os,
        id: &id,
        had_app,
        old: &old,
        classic: &classic,
    };
    if let Err(reason) = run_new_service(layout, os) {
        return Err(InstallError::RolledBack(undo.roll_back(reason)));
    }

    if !legacy.is_none() {
        enter(progress, Stage::MovingStartup);
        if let Err(error) = startup::convert(os, layout, &legacy) {
            let problem = undo.roll_back(error.to_string());
            return Err(match error {
                InstallError::PermissionRefused => {
                    tracing::warn!("setup rolled back after a refused prompt: {problem}");
                    InstallError::PermissionRefused
                }
                _ => InstallError::RolledBack(problem),
            });
        }
    }

    enter(progress, Stage::Shortcuts);
    let mut warnings = Vec::new();
    for result in [
        shell::write_shortcuts(os, layout),
        shell::write_uninstall_entry(os, layout, &manifest.version),
    ] {
        if let Err(error) = result {
            tracing::warn!(%error, "setup could not write the shortcuts or the Uninstall entry");
            warnings.push(error);
        }
    }

    if had_app {
        remove_tree(&old);
    }
    if !classic.is_empty() {
        migrate::remove_classic_gpu_values(os, layout.root(), &classic);
        migrate::remove_classic_old(layout.root(), &classic, &id);
    }
    tracing::info!("setup done version={}", manifest.version);
    // The install is final here: a refresh that is refused or fails changes nothing of it (the old DLL keeps working).
    let _ = maybe_refresh_lock_screen(layout, os);
    Ok(InstallReport {
        version: manifest.version.clone(),
        replaced_previous: had_app,
        warnings,
    })
}

/// What the lock screen step after an install did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshOutcome {
    /// The lock screen is off, the package carries no lock screen DLL or the installed DLL is the new one: nothing was asked.
    NotNeeded,
    /// The elevated helper replaced the installed DLL.
    Refreshed,
    /// The Windows prompt was refused: nothing was changed.
    Refused,
    /// The helper did not replace the DLL (the reason, in words).
    Failed(String),
}

/// The line the setup log gets for `outcome`; none when nothing was asked.
#[must_use]
pub fn refresh_log_line(outcome: &RefreshOutcome) -> Option<String> {
    match outcome {
        RefreshOutcome::NotNeeded => None,
        RefreshOutcome::Refreshed => Some("setup lock screen refreshed".to_owned()),
        RefreshOutcome::Refused => Some("setup lock screen refresh refused".to_owned()),
        RefreshOutcome::Failed(reason) => Some(format!("setup lock screen refresh failed ({reason})")),
    }
}

/// D-17, the updater's matching elevated step: when the lock screen is on and the DLL the install just put into `App\` differs from the
/// installed one, asks the helper of the new `App\` for `lock-refresh` (one Windows prompt) and logs the result.
///
/// It runs after the install is final and never undoes it: a refused or failed refresh (a refresh over a DLL that LogonUI has loaded
/// fails with exit 7 and keeps the old DLL) leaves the old DLL working with the new app (the config format is versioned) and the next
/// Apply in the Lock Screen dialog installs the new one. The new DLL's digest is its entry in the installed `files.json`.
pub fn maybe_refresh_lock_screen(layout: &Layout, os: &dyn InstallOs) -> RefreshOutcome {
    let new_digest = fs::read(layout.manifest_path())
        .ok()
        .and_then(|bytes| PackageManifest::from_json(&bytes).ok())
        .and_then(|manifest| {
            manifest
                .files
                .into_iter()
                .find(|entry| entry.path == sucrose_core::lock_screen::DLL_FILE)
        })
        .map(|entry| entry.sha256);
    let outcome = refresh_when_changed(new_digest.as_deref(), &startup::helper_exe(layout), os);
    if let Some(line) = refresh_log_line(&outcome) {
        match outcome {
            RefreshOutcome::Refreshed => tracing::info!("{line}"),
            _ => tracing::warn!("{line}"),
        }
    }
    outcome
}

/// The rule of [`maybe_refresh_lock_screen`] for the digest `new_digest` of the new DLL (none when the package carries no DLL).
fn refresh_when_changed(new_digest: Option<&str>, helper: &Path, os: &dyn InstallOs) -> RefreshOutcome {
    let Some(new_digest) = new_digest else {
        return RefreshOutcome::NotNeeded;
    };
    if !os.lock_screen_registered() {
        return RefreshOutcome::NotNeeded;
    }
    if os
        .installed_lock_dll_sha256()
        .is_some_and(|installed| installed.eq_ignore_ascii_case(new_digest))
    {
        return RefreshOutcome::NotNeeded;
    }
    match os.refresh_lock_screen(helper) {
        Ok(()) => RefreshOutcome::Refreshed,
        Err(ElevateError::UacRefused) => RefreshOutcome::Refused,
        Err(ElevateError::Failed(reason)) => RefreshOutcome::Failed(reason),
        Err(ElevateError::Refused) => RefreshOutcome::Failed(
            "the helper refused: the provider is not registered for the installed DLL or its folder is not trusted"
                .to_owned(),
        ),
        Err(error @ ElevateError::NotKept) => RefreshOutcome::Failed(error.to_string()),
    }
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

/// Asks the service listening on `endpoint` to close for the install ([`Launch::CloseForUpdate`]) and reads its one answer.
///
/// The exchange runs on a thread of its own because a pipe read has no timeout; a service that does not answer within `wait` is an
/// error, never a hang (the helper thread ends when the service's end of the connection does).
///
/// # Errors
/// The service cannot be reached, answers [`LaunchReply::Refused`] or something else than [`LaunchReply::Closing`], or does not
/// answer in time.
pub fn ask_service_to_close(endpoint: &str, wait: Duration) -> Result<(), String> {
    let (result, answer) = mpsc::channel();
    let endpoint = endpoint.to_owned();
    thread::Builder::new()
        .name("close-request".to_owned())
        .spawn(move || {
            // The receiver is gone after a timeout; the answer is then of no use.
            let _ = result.send(exchange_close(&endpoint));
        })
        .map_err(|error| format!("cannot start the request thread: {error}"))?;
    match answer.recv_timeout(wait) {
        Ok(Ok(LaunchReply::Closing)) => Ok(()),
        Ok(Ok(LaunchReply::Refused { reason })) => Err(reason),
        Ok(Ok(other)) => Err(format!("unexpected answer {other:?}")),
        Ok(Err(error)) => Err(error),
        Err(_) => Err("the service did not answer in time".to_owned()),
    }
}

/// One request and one reply on a connection of its own.
fn exchange_close(endpoint: &str) -> Result<LaunchReply, String> {
    let mut connection =
        sucrose_ipc::connect(endpoint).map_err(|error| format!("cannot reach the service: {error}"))?;
    connection
        .send(&ToService::Launch(Launch::CloseForUpdate))
        .map_err(|error| format!("cannot send the request: {error}"))?;
    connection
        .recv::<LaunchReply>()
        .map_err(|error| format!("cannot read the answer: {error}"))
}

/// Ends the processes whose program file lies inside the App folder (and only those: never the C# folders beside it).
///
/// When processes run there, the running Sucrose is first asked to close (as the legacy Bundle closed it), then the processes found
/// before that request that are still running are stopped; the answer to the request decides nothing.
fn close_app(os: &dyn InstallOs, app: &Path) -> Result<(), InstallError> {
    let pids = os.processes_under(app).map_err(InstallError::Os)?;
    if pids.is_empty() {
        return Ok(());
    }
    tracing::info!("setup closing processes={}", pids.len());
    match os.ask_sucrose_to_close() {
        Ok(()) => tracing::info!("setup asked Sucrose to close"),
        Err(reason) => tracing::info!(%reason, "setup could not ask Sucrose to close"),
    }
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

/// What a rollback after the swap needs.
struct Undo<'a> {
    layout: &'a Layout,
    os: &'a dyn InstallOs,
    id: &'a str,
    had_app: bool,
    old: &'a Path,
    classic: &'a [&'static str],
}

impl Undo<'_> {
    /// Puts the previous install back after the swap: ends what the new files started, moves the new folder away and deletes it,
    /// renames the previous folder and the classic folders back and starts the previous service. The text is the reason, with what
    /// could not be put back.
    fn roll_back(&self, reason: String) -> String {
        tracing::warn!("setup rolled back reason={reason}");
        let layout = self.layout;
        let app = layout.app();
        match self.os.processes_under(&app) {
            Ok(pids) if !pids.is_empty() => {
                if let Err(error) = self.os.stop(&pids) {
                    tracing::warn!(%error, "setup could not end the new service");
                }
            }
            Ok(_) => {}
            Err(error) => tracing::warn!(%error, "setup could not list the new service"),
        }
        let failed = layout.staging(self.id);
        let mut problem = None;
        match rename_retry(&app, &failed) {
            Err(error) => problem = Some(format!("the new program files could not be moved away: {error}")),
            Ok(()) => {
                remove_tree(&failed);
                if self.had_app {
                    match rename_retry(self.old, &app) {
                        Err(error) => {
                            problem = Some(format!("the previous program files could not be put back: {error}"));
                        }
                        Ok(()) => {
                            if let Err(error) = self.os.start_service(&layout.service_exe()) {
                                tracing::warn!(%error, "setup could not start the previous service");
                            }
                        }
                    }
                }
            }
        }
        if let Err(error) = migrate::restore_classic(layout.root(), self.classic, self.id) {
            problem.get_or_insert(error);
        }
        match problem {
            Some(problem) => format!("{reason}; {problem}"),
            None => reason,
        }
    }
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
    migrate::recover_classic(layout.root()).map_err(io_error("cannot put the classic program folders back"))?;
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
pub(crate) fn rename_retry(from: &Path, to: &Path) -> io::Result<()> {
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

pub(crate) fn remove_tree(path: &Path) {
    if let Err(error) = fs::remove_dir_all(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!(path = %path.display(), %error, "setup could not delete a folder");
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    const NEW_DIGEST: &str = "aa11";
    const OLD_DIGEST: &str = "bb22";

    /// An OS that answers only the three calls of the lock screen step; every other call is a test bug.
    struct LockOnly {
        registered: bool,
        installed: Option<String>,
        answer: Result<(), ElevateError>,
        asked: RefCell<Vec<PathBuf>>,
        looked: Cell<u32>,
    }

    impl LockOnly {
        fn new(registered: bool, installed: Option<&str>, answer: Result<(), ElevateError>) -> Self {
            Self {
                registered,
                installed: installed.map(str::to_owned),
                answer,
                asked: RefCell::new(Vec::new()),
                looked: Cell::new(0),
            }
        }
    }

    impl InstallOs for LockOnly {
        fn processes_under(&self, _folder: &Path) -> Result<Vec<u32>, String> {
            unreachable!("not part of the lock screen step")
        }
        fn ask_sucrose_to_close(&self) -> Result<(), String> {
            unreachable!("not part of the lock screen step")
        }
        fn stop(&self, _pids: &[u32]) -> Result<(), String> {
            unreachable!("not part of the lock screen step")
        }
        fn start_service(&self, _exe: &Path) -> Result<u32, String> {
            unreachable!("not part of the lock screen step")
        }
        fn alive_after(&self, _pid: u32, _window: Duration) -> bool {
            unreachable!("not part of the lock screen step")
        }
        fn legacy_priority_exists(&self, _launcher: &Path) -> Result<bool, String> {
            unreachable!("not part of the lock screen step")
        }
        fn legacy_task_exists(&self) -> Result<bool, String> {
            unreachable!("not part of the lock screen step")
        }
        fn legacy_run_value_exists(&self) -> Result<bool, String> {
            unreachable!("not part of the lock screen step")
        }
        fn remove_legacy_run_value(&self) -> Result<(), String> {
            unreachable!("not part of the lock screen step")
        }
        fn remove_legacy_task(&self) -> Result<(), String> {
            unreachable!("not part of the lock screen step")
        }
        fn enable_run_value(&self, _exe: &Path) -> Result<(), String> {
            unreachable!("not part of the lock screen step")
        }
        fn enable_task(&self, _exe: &Path) -> Result<(), String> {
            unreachable!("not part of the lock screen step")
        }
        fn replace_legacy_priority(&self, _helper: &Path) -> Result<(), ElevateError> {
            unreachable!("not part of the lock screen step")
        }
        fn lock_screen_registered(&self) -> bool {
            self.looked.set(self.looked.get() + 1);
            self.registered
        }
        fn installed_lock_dll_sha256(&self) -> Option<String> {
            self.installed.clone()
        }
        fn refresh_lock_screen(&self, helper: &Path) -> Result<(), ElevateError> {
            self.asked.borrow_mut().push(helper.to_path_buf());
            self.answer.clone()
        }
        fn remove_gpu_values_under(&self, _folder: &Path) -> Result<Vec<String>, String> {
            unreachable!("not part of the lock screen step")
        }
        fn shell_folders(&self) -> Result<InstallFolders, String> {
            unreachable!("not part of the lock screen step")
        }
        fn create_shortcut(&self, _link: &Path, _target: &Path, _icon: &Path) -> Result<(), String> {
            unreachable!("not part of the lock screen step")
        }
        fn write_uninstall_entry(&self, _values: &UninstallValues) -> Result<(), String> {
            unreachable!("not part of the lock screen step")
        }
    }

    fn helper() -> PathBuf {
        PathBuf::from("App").join("sucrose-elevate.exe")
    }

    #[test]
    fn an_update_with_the_lock_screen_on_and_a_new_dll_runs_lock_refresh_once() {
        let os = LockOnly::new(true, Some(OLD_DIGEST), Ok(()));
        let outcome = refresh_when_changed(Some(NEW_DIGEST), &helper(), &os);
        assert_eq!(outcome, RefreshOutcome::Refreshed);
        assert_eq!(
            refresh_log_line(&outcome).as_deref(),
            Some("setup lock screen refreshed")
        );
        assert_eq!(*os.asked.borrow(), vec![helper()]);
        // A registered provider whose DLL file is gone differs from the new one too.
        let missing = LockOnly::new(true, None, Ok(()));
        assert_eq!(
            refresh_when_changed(Some(NEW_DIGEST), &helper(), &missing),
            RefreshOutcome::Refreshed
        );
    }

    #[test]
    fn an_update_without_the_lock_screen_or_with_the_same_dll_asks_nothing() {
        let off = LockOnly::new(false, Some(OLD_DIGEST), Ok(()));
        let same = LockOnly::new(true, Some("AA11"), Ok(()));
        let no_dll = LockOnly::new(true, Some(OLD_DIGEST), Ok(()));
        for (os, digest) in [(&off, Some(NEW_DIGEST)), (&same, Some(NEW_DIGEST)), (&no_dll, None)] {
            let outcome = refresh_when_changed(digest, &helper(), os);
            assert_eq!(outcome, RefreshOutcome::NotNeeded);
            assert_eq!(refresh_log_line(&outcome), None);
            assert!(os.asked.borrow().is_empty(), "no prompt may be asked");
        }
        // The package without a DLL does not even read the provider keys.
        assert_eq!(no_dll.looked.get(), 0);
    }

    #[test]
    fn a_refused_lock_refresh_keeps_the_update_and_logs_it() {
        let os = LockOnly::new(true, Some(OLD_DIGEST), Err(ElevateError::UacRefused));
        let outcome = refresh_when_changed(Some(NEW_DIGEST), &helper(), &os);
        assert_eq!(outcome, RefreshOutcome::Refused);
        assert_eq!(
            refresh_log_line(&outcome).as_deref(),
            Some("setup lock screen refresh refused")
        );
        assert_eq!(
            os.asked.borrow().len(),
            1,
            "the prompt is asked once and never repeated"
        );
    }

    #[test]
    fn a_failed_lock_refresh_logs_its_reason() {
        // The exit 7 of a DLL that LogonUI holds reaches the setup as this reason; the old DLL keeps working.
        let os = LockOnly::new(
            true,
            Some(OLD_DIGEST),
            Err(ElevateError::Failed("a file step failed".to_owned())),
        );
        let outcome = refresh_when_changed(Some(NEW_DIGEST), &helper(), &os);
        assert_eq!(outcome, RefreshOutcome::Failed("a file step failed".to_owned()));
        assert_eq!(
            refresh_log_line(&outcome).as_deref(),
            Some("setup lock screen refresh failed (a file step failed)")
        );
        assert_eq!(os.asked.borrow().len(), 1);
    }
}
