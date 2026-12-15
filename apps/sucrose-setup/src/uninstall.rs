//! The uninstaller engine (SVC-04, D-10). Not implemented yet.

use std::{
    any::Any,
    fmt,
    path::{Path, PathBuf},
};

use sucrose_platform::{
    ElevateError,
    install::{InstallFolders, MachineEntries},
};

use crate::layout::Layout;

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
}

/// Whether `layout` holds a Rust install; the first look into the root.
pub fn rust_install_present(layout: &Layout, os: &dyn UninstallOs) -> bool {
    let _ = (layout, os);
    true
}

/// Uninstalls the Rust install of `layout`.
pub fn run_uninstall(layout: &Layout, choice: Choice, quiet: bool, os: &dyn UninstallOs) -> UninstallOutcome {
    let _ = (layout, choice, quiet, os);
    UninstallOutcome::Failed("not implemented".to_owned())
}

/// Starts a temporary copy of `exe` when it lies inside the root.
///
/// # Errors
/// The copy or its start failed.
pub fn relaunch_from_temp(
    layout: &Layout,
    exe: &Path,
    args: &[String],
    temp: &Path,
    os: &dyn UninstallOs,
) -> Result<bool, String> {
    let _ = (layout, exe, args, temp, os);
    Ok(false)
}

/// Deletes the temporary copy `copy` after this process has ended.
pub fn delete_copy_after_exit(layout: &Layout, copy: &Path, os: &dyn UninstallOs) -> bool {
    let _ = (layout, copy, os);
    false
}
