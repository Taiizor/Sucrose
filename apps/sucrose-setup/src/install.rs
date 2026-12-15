//! The install engine (SVC-04, D-04, D-09): verify the package, stage it beside the install, swap it in and roll back on any
//! failure, so the previous install keeps working.
//!
//! The engine reaches the OS only through [`InstallOs`] (the real one, [`RealOs`], is a thin layer over
//! `sucrose_platform::install` and std), so every test runs on a temp root with a fake and never touches a real install.

#![allow(unused_imports)]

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
use sucrose_update::package::{Package, PackageError, PackageManifest, sha256_of};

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

/// Installs the package into the layout.
///
/// # Errors
/// Always yet.
pub fn run_install<R: Read + Seek>(
    _layout: &Layout,
    _package: &mut Package<R>,
    _os: &dyn InstallOs,
    _progress: &mut dyn FnMut(Stage),
) -> Result<InstallReport, InstallError> {
    Err(InstallError::RolledBack("not yet".to_owned()))
}
