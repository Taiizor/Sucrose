//! The uninstaller engine (SVC-04, D-10): it acts only on a Rust install (`App\files.json` present), takes the installer's lock,
//! stops the processes under the root, removes every startup entry, GPU-preference value, shortcut and machine-wide entry of
//! Sucrose, the Uninstall entry, the root folder and, when chosen, the data folder.
//!
//! The engine reaches the OS only through [`UninstallOs`] (the real one, [`RealUninstallOs`], is a thin layer over
//! `sucrose_platform` and std), so every test runs on a temp root with a fake and never touches a real install, the registry,
//! the shortcuts or the data folder. The uninstaller runs from a temporary copy of the setup ([`relaunch_from_temp`]) because the
//! setup of the install lives inside the folder that is deleted; the copy deletes itself after it ends ([`delete_copy_after_exit`]).

use std::{
    any::Any,
    fmt, fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use sucrose_platform::{
    ElevateError, ElevatedVerb,
    autostart::SCHEDULER_TASK,
    install::{self as platform, InstallFolders, MachineEntries, SHORTCUT_NAME, is_under},
};

use crate::{install::RealOs, layout::Layout, startup};

/// The argument the first run passes to its temporary copy.
pub const RELAUNCHED_ARGUMENT: &str = "--relaunched";
/// How often removing a folder is tried (a scanner or the shell may hold a handle for a moment), with [`REMOVE_PAUSE`] between.
const REMOVE_TRIES: u32 = 5;
const REMOVE_PAUSE: Duration = Duration::from_millis(300);
/// The Userinit value as the details of an entry left name it.
const USERINIT_SETTING: &str = r"HKLM\Software\Microsoft\Windows NT\CurrentVersion\Winlogon\Userinit";
/// The record key of the power overrides and the saved Userinit value, as the details name them.
const POWER_SETTING: &str = r"HKLM\Software\Sucrose\PowerOverride";
const BACKUP_SETTING: &str = r"HKLM\Software\Sucrose\UserinitBackup";
/// The lock screen's provider key as the details of an entry left name it (05-113): the key LogonUI lists the provider under.
const LOCK_SCREEN_SETTING: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers\{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}";
/// The lock screen's install folder as the details of an entry left name it.
const LOCK_SCREEN_FOLDER_SETTING: &str = r"%ProgramFiles%\Sucrose\LockScreen";

/// The start of the name of the temporary copy the uninstaller runs from.
pub const TEMP_COPY_PREFIX: &str = "Sucrose-Uninstall-";

/// What the user chose to do with the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Remove Sucrose and keep the data folder.
    KeepSettings,
    /// Remove Sucrose and the data folder.
    DeleteSettings,
}

impl fmt::Display for Choice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::KeepSettings => "keep-settings",
            Self::DeleteSettings => "delete-settings",
        })
    }
}

/// How an uninstall ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UninstallOutcome {
    /// Everything was removed.
    Removed,
    /// Everything but one machine-wide entry was removed because Windows' prompt was refused; the text names each entry left.
    EntryLeft(String),
    /// A step failed; the install is still there and a second try can finish.
    Failed(String),
    /// There is no Rust install: nothing was changed.
    NotInstalled,
}

/// Why the setup lock could not be taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockError {
    /// An install or another uninstall holds it.
    Held,
    /// The lock file could not be opened or locked.
    Failed(String),
}

/// What holds the lock; dropping it releases it.
pub type Held = Box<dyn Any>;

/// The OS calls of an uninstall.
pub trait UninstallOs {
    /// Whether the file list `manifest` of an installed App exists.
    fn manifest_exists(&self, manifest: &Path) -> bool;
    /// Takes the lock file `path`.
    ///
    /// # Errors
    /// [`LockError::Held`] when another setup holds it.
    fn lock(&self, path: &Path) -> Result<Held, LockError>;
    /// The processes whose program file lies inside `folder`.
    ///
    /// # Errors
    /// The process list cannot be read.
    fn processes_under(&self, folder: &Path) -> Result<Vec<u32>, String>;
    /// Ends the processes `pids`.
    ///
    /// # Errors
    /// A process could not be ended.
    fn stop(&self, pids: &[u32]) -> Result<(), String>;
    /// Whether the desktop icons are hidden now.
    fn desktop_icons_hidden(&self) -> bool;
    /// Shows the desktop icons.
    ///
    /// # Errors
    /// The shell refused.
    fn show_desktop_icons(&self) -> Result<(), String>;
    /// Deletes Sucrose's own Run value.
    ///
    /// # Errors
    /// The registry refused.
    fn disable_run_value(&self) -> Result<(), String>;
    /// Deletes Sucrose's own scheduled task.
    ///
    /// # Errors
    /// The Task Scheduler refused.
    fn disable_task(&self) -> Result<(), String>;
    /// Which machine-wide entries exist for the service program `service_exe`.
    ///
    /// # Errors
    /// The registry cannot be read.
    fn machine_entries(&self, service_exe: &Path) -> Result<MachineEntries, String>;
    /// The Winlogon Userinit value now, for the details of an entry left.
    fn userinit_value(&self) -> Option<String>;
    /// Runs the helper `helper` with the verb `uninstall-machine` through the OS prompt.
    ///
    /// # Errors
    /// The prompt was refused or the helper failed.
    fn uninstall_machine(&self, helper: &Path) -> Result<(), ElevateError>;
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
    /// The path the shortcut file `link` starts; `None` when there is no such file.
    fn shortcut_target(&self, link: &Path) -> Option<PathBuf>;
    /// Deletes the shortcut file `link`.
    ///
    /// # Errors
    /// The file could not be deleted.
    fn remove_shortcut(&self, link: &Path) -> Result<(), String>;
    /// Deletes the Apps and features entry.
    ///
    /// # Errors
    /// The registry refused.
    fn remove_uninstall_entry(&self) -> Result<(), String>;
    /// The data folder of the current user.
    fn data_dir(&self) -> Option<PathBuf>;
    /// Starts `exe` with `args` and does not wait for it.
    ///
    /// # Errors
    /// The program could not be started.
    fn start_detached(&self, exe: &Path, args: &[String]) -> Result<(), String>;
    /// Deletes the file `file` after this process has ended.
    ///
    /// # Errors
    /// The command did not start.
    fn delete_after_exit(&self, file: &Path) -> Result<(), String>;
    /// Deletes the file or folder `path` (a folder with everything in it), trying again when the OS refuses; a missing path is
    /// success. The real answer is the file system; a test overrides it to make a removal fail part way.
    ///
    /// # Errors
    /// The path could not be deleted.
    fn remove_path(&self, path: &Path) -> Result<(), String> {
        remove_any(path)
    }
}

/// Whether `layout` holds a Rust install: `App\files.json` exists. This is the first look into the root; without it the
/// uninstall logs `uninstall not installed` and changes nothing (T-05-191: a C# install is never removed by this program).
pub fn rust_install_present(layout: &Layout, os: &dyn UninstallOs) -> bool {
    let present = os.manifest_exists(&layout.manifest_path());
    if !present {
        tracing::info!("uninstall not installed");
    }
    present
}

fn failed(step: &str, error: &str) -> String {
    tracing::error!(%error, "uninstall step={step} failed");
    format!("{step}: {error}")
}

/// Notes the failure of `step` in `problems`; the uninstall goes on with the other steps and then keeps the install.
fn record(problems: &mut Vec<String>, step: &str, result: Result<(), String>) {
    if let Err(error) = result {
        problems.push(failed(step, &error));
    }
}

/// The data folder to remove for `choice`: none for Keep Settings; for Delete Settings the folder the OS names, when it is a
/// folder that is none of the places this program must never remove (not absolute, a drive root, the install root or a folder that
/// holds it or lies inside it).
fn data_folder(layout: &Layout, choice: Choice, os: &dyn UninstallOs) -> Result<Option<PathBuf>, String> {
    if choice == Choice::KeepSettings {
        return Ok(None);
    }
    let Some(data) = os.data_dir() else {
        return Ok(None);
    };
    let (data_text, root_text) = (data.to_string_lossy(), layout.root().to_string_lossy());
    let unsafe_folder = !data.is_absolute()
        || data.file_name().is_none()
        || data.parent().is_none()
        || data == layout.root()
        || is_under(&data_text, &root_text)
        || is_under(&root_text, &data_text);
    if unsafe_folder {
        tracing::error!("uninstall refuses the data folder");
        return Err("the data folder is not a folder the uninstaller may remove".to_owned());
    }
    Ok(Some(data))
}

/// Removes the folder `path` with everything in it, trying again a few times when the OS refuses; a missing folder is success.
fn remove_tree(path: &Path) -> Result<(), String> {
    retry_remove(path, |target| fs::remove_dir_all(target))
}

/// Removes the file or folder `path` (a folder with everything in it), trying again a few times; a missing path is success.
fn remove_any(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("{}: {error}", path.display())),
        Ok(meta) if meta.is_file() => retry_remove(path, |target| fs::remove_file(target)),
        Ok(_) => remove_tree(path),
    }
}

/// Runs `remove` on `path` up to [`REMOVE_TRIES`] times; a missing path is success.
fn retry_remove(path: &Path, remove: impl Fn(&Path) -> std::io::Result<()>) -> Result<(), String> {
    let mut last = String::new();
    for attempt in 0..REMOVE_TRIES {
        match remove(path) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => last = error.to_string(),
        }
        if attempt + 1 < REMOVE_TRIES {
            thread::sleep(REMOVE_PAUSE);
        }
    }
    Err(format!("{}: {last}", path.display()))
}

/// The short names and the details of the machine-wide entries `entries`: one name per entry for the log, and one line per entry (its
/// setting, and its value when it is the Userinit value) for the page and for Copy Entry Details.
fn describe(entries: MachineEntries, os: &dyn UninstallOs) -> (String, String) {
    let mut names = Vec::new();
    let mut lines = Vec::new();
    if entries.userinit_token {
        names.push("Userinit");
        let value = os.userinit_value().unwrap_or_else(|| "(unreadable)".to_owned());
        lines.push(format!("{USERINIT_SETTING} = {value}"));
    }
    if entries.power_overrides {
        names.push("PowerOverride");
        lines.push(POWER_SETTING.to_owned());
    }
    if entries.userinit_backup {
        names.push("UserinitBackup");
        lines.push(BACKUP_SETTING.to_owned());
    }
    if entries.lock_screen {
        names.push("LockScreen");
        lines.push(LOCK_SCREEN_SETTING.to_owned());
        lines.push(LOCK_SCREEN_FOLDER_SETTING.to_owned());
    }
    (names.join(","), lines.join("\n"))
}

/// The machine-wide step: one prompt, only when an unelevated read finds an entry (or cannot tell). Returns the details of what
/// was left when the prompt was refused or the helper failed, which never stops the rest of the uninstall.
fn machine_step(layout: &Layout, os: &dyn UninstallOs) -> Option<String> {
    let entries = match os.machine_entries(&layout.service_exe()) {
        Ok(entries) => Some(entries),
        Err(error) => {
            tracing::warn!(%error, "uninstall machine entries unreadable");
            None
        }
    };
    // A read that cannot tell is not "none": the helper's work is idempotent, so it is asked.
    if entries.is_some_and(|known| !known.any()) {
        return None;
    }
    let wanted = entries.unwrap_or(MachineEntries {
        userinit_token: true,
        power_overrides: true,
        userinit_backup: true,
        lock_screen: true,
    });
    match os.uninstall_machine(&startup::helper_exe(layout)) {
        Ok(()) => None,
        Err(error) => {
            let (names, details) = describe(wanted, os);
            tracing::warn!(%error, "uninstall machine step not done");
            tracing::warn!("uninstall entry left={names}");
            Some(details)
        }
    }
}

/// Uninstalls the Rust install of `layout` (D-10). `quiet` is the form without a window (`--uninstall -s`); it only changes what is
/// logged, because the engine itself shows nothing. Every outcome but [`UninstallOutcome::Removed`] is explained in the setup log.
pub fn run_uninstall(layout: &Layout, choice: Choice, quiet: bool, os: &dyn UninstallOs) -> UninstallOutcome {
    if !rust_install_present(layout, os) {
        return UninstallOutcome::NotInstalled;
    }
    let held = match os.lock(&layout.lock_path()) {
        Ok(held) => held,
        Err(LockError::Held) => {
            tracing::warn!("setup already running");
            return UninstallOutcome::Failed("setup already running".to_owned());
        }
        Err(LockError::Failed(error)) => return UninstallOutcome::Failed(failed("lock", &error)),
    };
    let data = match data_folder(layout, choice, os) {
        Ok(data) => data,
        Err(error) => return UninstallOutcome::Failed(error),
    };
    tracing::info!("uninstall started choice={choice} quiet={quiet}");
    remove_everything(layout, os, held, data.as_deref())
}

/// Removes everything inside the install root but the file list (`App\files.json`) and the lock file, which stay until the last
/// step. Every entry is tried; the first failure is returned.
fn remove_root_content(layout: &Layout, os: &dyn UninstallOs) -> Result<(), String> {
    let same = |path: &Path, other: &Path| {
        path.file_name().map(|name| name.to_ascii_lowercase())
            == other.file_name().map(|name| name.to_ascii_lowercase())
    };
    let (app, manifest, lock) = (layout.app(), layout.manifest_path(), layout.lock_path());
    let mut first = None;
    let mut remove = |path: &Path| {
        if let Err(error) = os.remove_path(path) {
            first.get_or_insert(error);
        }
    };
    let names = |folder: &Path| -> Vec<PathBuf> {
        fs::read_dir(folder)
            .map(|entries| entries.filter_map(Result::ok).map(|entry| entry.path()).collect())
            .unwrap_or_default()
    };
    for path in names(layout.root()) {
        if same(&path, &lock) {
            continue;
        }
        if same(&path, &app) {
            for inner in names(&path) {
                if !same(&inner, &manifest) {
                    remove(&inner);
                }
            }
        } else {
            remove(&path);
        }
    }
    first.map_or(Ok(()), Err)
}

fn remove_everything(layout: &Layout, os: &dyn UninstallOs, held: Held, data: Option<&Path>) -> UninstallOutcome {
    let root = layout.root();
    match os.processes_under(root) {
        Ok(pids) if pids.is_empty() => {}
        Ok(pids) => {
            if let Err(error) = os.stop(&pids) {
                return UninstallOutcome::Failed(failed("stop", &error));
            }
        }
        Err(error) => return UninstallOutcome::Failed(failed("processes", &error)),
    }
    let mut problems = Vec::new();
    if os.desktop_icons_hidden() {
        record(&mut problems, "desktop icons", os.show_desktop_icons());
    }
    record(&mut problems, "startup value", os.disable_run_value());
    record(&mut problems, "startup task", os.disable_task());
    let entry_left = machine_step(layout, os);
    match os.remove_gpu_values_under(root) {
        Ok(names) => tracing::info!("uninstall gpu values={}", names.len()),
        Err(error) => problems.push(failed("gpu preferences", &error)),
    }
    // A step that failed keeps the install (its file list, the Apps and features entry and the shortcuts), so a second try finds
    // it and finishes (WR-10).
    if let Some(problem) = problems.into_iter().next() {
        return UninstallOutcome::Failed(problem);
    }
    // The folders go before the entries that lead to them: the data folder first (while the file list still marks the
    // install), then the content of the root but the file list and the lock. A failed removal leaves the file list, so the
    // retry finds the install again, and the Apps and features entry, so the person can start the uninstall again.
    if let Some(folder) = data
        && let Err(error) = os.remove_path(folder)
    {
        return UninstallOutcome::Failed(failed("data folder", &error));
    }
    if let Err(error) = remove_root_content(layout, os) {
        return UninstallOutcome::Failed(failed("install folder", &error));
    }
    let mut problems = Vec::new();
    match os.shell_folders() {
        Ok(folders) => {
            for folder in [folders.desktop, folders.programs] {
                let link = folder.join(SHORTCUT_NAME);
                let ours = os
                    .shortcut_target(&link)
                    .is_some_and(|target| is_under(&target.to_string_lossy(), &root.to_string_lossy()));
                if ours {
                    record(&mut problems, "shortcut", os.remove_shortcut(&link));
                }
            }
        }
        Err(error) => problems.push(failed("shortcuts", &error)),
    }
    record(&mut problems, "uninstall entry", os.remove_uninstall_entry());
    if let Some(problem) = problems.into_iter().next() {
        return UninstallOutcome::Failed(problem);
    }
    // Windows cannot delete an open file: the lock is released right before the root, Setup.lock included, is deleted.
    drop(held);
    if let Err(error) = remove_tree(root) {
        return UninstallOutcome::Failed(failed("install folder", &error));
    }
    tracing::info!("uninstall done");
    entry_left.map_or(UninstallOutcome::Removed, UninstallOutcome::EntryLeft)
}

/// A name for a temporary copy that is not the name of another run's.
fn unique_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    format!("{:x}-{nanos:x}", std::process::id())
}

/// Whether the setup `exe` has to run from a temporary copy: it lies inside the install root and `args` do not carry `--relaunched`
/// yet.
#[must_use]
pub fn runs_from_root(layout: &Layout, exe: &Path, args: &[String]) -> bool {
    !args.iter().any(|arg| arg == RELAUNCHED_ARGUMENT)
        && is_under(&exe.to_string_lossy(), &layout.root().to_string_lossy())
}

/// Starts a temporary copy of `exe` with `args` and `--relaunched` when `exe` lies inside the install root and `args` do not carry
/// `--relaunched` already: the setup of an install is a file of the folder the uninstall deletes. Returns whether a copy was
/// started, in which case the caller ends without taking any lock (the copy takes it). `temp` is the folder of the copy
/// (`std::env::temp_dir()` in the program).
///
/// # Errors
/// The copy could not be made or started; nothing is left behind then.
pub fn relaunch_from_temp(
    layout: &Layout,
    exe: &Path,
    args: &[String],
    temp: &Path,
    os: &dyn UninstallOs,
) -> Result<bool, String> {
    if !runs_from_root(layout, exe, args) {
        return Ok(false);
    }
    fs::create_dir_all(temp).map_err(|error| format!("the temporary folder: {error}"))?;
    let copy = temp.join(format!("{TEMP_COPY_PREFIX}{}.exe", unique_id()));
    fs::copy(exe, &copy).map_err(|error| format!("the temporary copy: {error}"))?;
    let mut all = args.to_vec();
    all.push(RELAUNCHED_ARGUMENT.to_owned());
    if let Err(error) = os.start_detached(&copy, &all) {
        let _ = fs::remove_file(&copy);
        return Err(format!("the temporary copy cannot start: {error}"));
    }
    tracing::info!("uninstall relaunched from a temporary copy");
    Ok(true)
}

/// Asks the OS to delete the temporary copy `copy` after this process has ended. Only a file named like a copy
/// (`Sucrose-Uninstall-*.exe`) that lies outside the install root is ever handed to the delete, so the setup of the install is
/// never deleted by it. Returns whether the delete was started.
pub fn delete_copy_after_exit(layout: &Layout, copy: &Path, os: &dyn UninstallOs) -> bool {
    let named_like_a_copy = copy.file_name().is_some_and(|name| {
        let name = name.to_string_lossy();
        name.starts_with(TEMP_COPY_PREFIX) && name.to_ascii_lowercase().ends_with(".exe")
    });
    if !named_like_a_copy || is_under(&copy.to_string_lossy(), &layout.root().to_string_lossy()) {
        return false;
    }
    match os.delete_after_exit(copy) {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(%error, "uninstall cannot delete its temporary copy");
            false
        }
    }
}

/// The real OS: processes, GPU values and folders through the install layer of `sucrose_platform`, the rest through its other calls.
#[derive(Debug, Default)]
pub struct RealUninstallOs {
    install: RealOs,
}

impl RealUninstallOs {
    /// A layer over the real OS.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl UninstallOs for RealUninstallOs {
    fn manifest_exists(&self, manifest: &Path) -> bool {
        manifest.is_file()
    }

    fn lock(&self, path: &Path) -> Result<Held, LockError> {
        // The file exists after an install; it is opened (and made when it is not there) the way the installer opens it.
        let file = fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(path)
            .map_err(|error| LockError::Failed(error.to_string()))?;
        match file.try_lock() {
            Ok(()) => Ok(Box::new(file)),
            Err(fs::TryLockError::WouldBlock) => Err(LockError::Held),
            Err(fs::TryLockError::Error(error)) => Err(LockError::Failed(error.to_string())),
        }
    }

    fn processes_under(&self, folder: &Path) -> Result<Vec<u32>, String> {
        crate::install::InstallOs::processes_under(&self.install, folder)
    }

    fn stop(&self, pids: &[u32]) -> Result<(), String> {
        crate::install::InstallOs::stop(&self.install, pids)
    }

    fn desktop_icons_hidden(&self) -> bool {
        sucrose_platform::current().desktop_icons_visible() == Some(false)
    }

    fn show_desktop_icons(&self) -> Result<(), String> {
        sucrose_platform::current()
            .set_desktop_icons_visible(true)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn disable_run_value(&self) -> Result<(), String> {
        sucrose_platform::disable_autostart().map_err(|error| error.to_string())
    }

    fn disable_task(&self) -> Result<(), String> {
        sucrose_platform::disable_scheduler_task(SCHEDULER_TASK).map_err(|error| error.to_string())
    }

    fn machine_entries(&self, service_exe: &Path) -> Result<MachineEntries, String> {
        platform::machine_entries(service_exe).map_err(|error| error.to_string())
    }

    fn userinit_value(&self) -> Option<String> {
        sucrose_platform::userinit::current_value().ok()
    }

    fn uninstall_machine(&self, helper: &Path) -> Result<(), ElevateError> {
        sucrose_platform::run_elevated_at(helper, ElevatedVerb::UninstallMachine)
    }

    fn remove_gpu_values_under(&self, folder: &Path) -> Result<Vec<String>, String> {
        crate::install::InstallOs::remove_gpu_values_under(&self.install, folder)
    }

    fn shell_folders(&self) -> Result<InstallFolders, String> {
        crate::install::InstallOs::shell_folders(&self.install)
    }

    fn shortcut_target(&self, link: &Path) -> Option<PathBuf> {
        if !link.is_file() {
            return None;
        }
        platform::shortcut_target(link).ok()
    }

    fn remove_shortcut(&self, link: &Path) -> Result<(), String> {
        platform::remove_shortcut(link).map_err(|error| error.to_string())
    }

    fn remove_uninstall_entry(&self) -> Result<(), String> {
        platform::remove_uninstall_entry().map_err(|error| error.to_string())
    }

    fn data_dir(&self) -> Option<PathBuf> {
        sucrose_core::paths::data_dir()
    }

    fn start_detached(&self, exe: &Path, args: &[String]) -> Result<(), String> {
        let mut command = Command::new(exe);
        command.args(args);
        sucrose_platform::spawn_detached(&mut command)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn delete_after_exit(&self, file: &Path) -> Result<(), String> {
        platform::delete_after_exit(file).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An OS that answers only the three calls of the machine-wide step; every other call is a test bug.
    struct MachineOnly {
        entries: Result<MachineEntries, String>,
        prompt: Result<(), ElevateError>,
        asked: std::cell::Cell<bool>,
    }

    impl UninstallOs for MachineOnly {
        fn manifest_exists(&self, _manifest: &Path) -> bool {
            unreachable!("not part of the machine step")
        }
        fn lock(&self, _path: &Path) -> Result<Held, LockError> {
            unreachable!("not part of the machine step")
        }
        fn processes_under(&self, _folder: &Path) -> Result<Vec<u32>, String> {
            unreachable!("not part of the machine step")
        }
        fn stop(&self, _pids: &[u32]) -> Result<(), String> {
            unreachable!("not part of the machine step")
        }
        fn desktop_icons_hidden(&self) -> bool {
            unreachable!("not part of the machine step")
        }
        fn show_desktop_icons(&self) -> Result<(), String> {
            unreachable!("not part of the machine step")
        }
        fn disable_run_value(&self) -> Result<(), String> {
            unreachable!("not part of the machine step")
        }
        fn disable_task(&self) -> Result<(), String> {
            unreachable!("not part of the machine step")
        }
        fn machine_entries(&self, _service_exe: &Path) -> Result<MachineEntries, String> {
            self.entries.clone()
        }
        fn userinit_value(&self) -> Option<String> {
            None
        }
        fn uninstall_machine(&self, _helper: &Path) -> Result<(), ElevateError> {
            self.asked.set(true);
            self.prompt.clone()
        }
        fn remove_gpu_values_under(&self, _folder: &Path) -> Result<Vec<String>, String> {
            unreachable!("not part of the machine step")
        }
        fn shell_folders(&self) -> Result<InstallFolders, String> {
            unreachable!("not part of the machine step")
        }
        fn shortcut_target(&self, _link: &Path) -> Option<PathBuf> {
            unreachable!("not part of the machine step")
        }
        fn remove_shortcut(&self, _link: &Path) -> Result<(), String> {
            unreachable!("not part of the machine step")
        }
        fn remove_uninstall_entry(&self) -> Result<(), String> {
            unreachable!("not part of the machine step")
        }
        fn data_dir(&self) -> Option<PathBuf> {
            unreachable!("not part of the machine step")
        }
        fn start_detached(&self, _exe: &Path, _args: &[String]) -> Result<(), String> {
            unreachable!("not part of the machine step")
        }
        fn delete_after_exit(&self, _file: &Path) -> Result<(), String> {
            unreachable!("not part of the machine step")
        }
    }

    fn lock_screen_only() -> MachineEntries {
        MachineEntries {
            lock_screen: true,
            ..MachineEntries::default()
        }
    }

    #[test]
    fn a_refused_prompt_names_the_lock_screen_entry_left() {
        let layout = Layout::new("target-uninstall-unit-never-created");
        let os = MachineOnly {
            entries: Ok(lock_screen_only()),
            prompt: Err(ElevateError::UacRefused),
            asked: std::cell::Cell::new(false),
        };

        let details = machine_step(&layout, &os).expect("a refused prompt leaves the lock screen");

        assert!(
            os.asked.get(),
            "an install whose only entry is the lock screen still asks for the prompt"
        );
        assert!(
            details.contains(LOCK_SCREEN_SETTING),
            "the provider key is named: {details}"
        );
        assert!(
            details.contains(LOCK_SCREEN_FOLDER_SETTING),
            "and the folder: {details}"
        );
        assert_eq!(details.lines().count(), 2, "nothing else is named: {details}");
        assert_eq!(
            LOCK_SCREEN_SETTING,
            format!(r"HKLM\{}", sucrose_platform::lock_screen::provider_list_key()),
            "the text names the key the helper deletes"
        );
        assert_eq!(
            crate::ui::uninstall::entry_names(&details),
            "Credential Providers {EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}, Sucrose LockScreen",
            "the end page's sentence"
        );
    }

    #[test]
    fn an_unreadable_machine_state_is_asked_and_names_the_lock_screen_too() {
        let layout = Layout::new("target-uninstall-unit-never-created");
        let os = MachineOnly {
            entries: Err("the registry cannot be read".to_owned()),
            prompt: Err(ElevateError::UacRefused),
            asked: std::cell::Cell::new(false),
        };

        let details = machine_step(&layout, &os).expect("a refused prompt leaves entries");

        assert!(os.asked.get());
        assert!(details.contains(LOCK_SCREEN_SETTING), "{details}");
    }

    #[test]
    fn no_entry_asks_nothing_and_a_done_prompt_leaves_nothing() {
        let layout = Layout::new("target-uninstall-unit-never-created");
        let none = MachineOnly {
            entries: Ok(MachineEntries::default()),
            prompt: Err(ElevateError::UacRefused),
            asked: std::cell::Cell::new(false),
        };
        assert!(machine_step(&layout, &none).is_none());
        assert!(!none.asked.get(), "no entry, no prompt");

        let done = MachineOnly {
            entries: Ok(lock_screen_only()),
            prompt: Ok(()),
            asked: std::cell::Cell::new(false),
        };
        assert!(machine_step(&layout, &done).is_none());
        assert!(done.asked.get());
    }
}
