//! The C# startup entry moves in the same mode (SVC-04, D-05).
//!
//! The C# app starts with Windows through one of three entries: Priority (its Launcher in the Winlogon `Userinit` value), the
//! scheduled task `\Sucrose\Autorun for Sucrose` or the Run value `Sucrose`. [`detect_legacy_entry`] reads the three before
//! anything is changed, and [`convert`] writes the entry of the Rust app in the mode found and removes the C# ones: the Run
//! value `Sucrose.Service` or the task `\Sucrose\Sucrose.Service` without a prompt, Priority through one prompt of the elevated
//! helper that replaces the C# token by the Rust one in a single write. Only the setup does this (Phase 3 D-08).

use std::{fmt, path::PathBuf};

use sucrose_platform::{ELEVATE_EXE, ElevateError};

use crate::{
    install::{InstallError, InstallOs},
    layout::Layout,
};

/// The C# Launcher, whose path is the token of a C# Priority startup: `<root>\Sucrose.Launcher\Sucrose.Launcher.exe`.
#[must_use]
pub fn launcher_exe(layout: &Layout) -> PathBuf {
    layout.root().join("Sucrose.Launcher").join("Sucrose.Launcher.exe")
}

/// The elevated helper of the installed App: `<root>\App\sucrose-elevate.exe`, the one file of the swapped, verified folder; its
/// path never comes from the command line, a setting or the environment (T-05-240).
#[must_use]
pub fn helper_exe(layout: &Layout) -> PathBuf {
    layout.app().join(ELEVATE_EXE)
}

/// How the C# app started with Windows, in the order D-05 reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupMode {
    /// The Winlogon `Userinit` value names the C# Launcher.
    Priority,
    /// The scheduled task `\Sucrose\Autorun for Sucrose` exists.
    Scheduler,
    /// The Run value `Sucrose` exists.
    Normal,
}

impl fmt::Display for StartupMode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Priority => "priority",
            Self::Scheduler => "scheduler",
            Self::Normal => "normal",
        })
    }
}

/// Which of the three C# startup entries exist.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LegacyEntry {
    /// The Userinit value holds the C# Launcher.
    pub priority: bool,
    /// The C# scheduled task exists.
    pub scheduler: bool,
    /// The C# Run value exists.
    pub normal: bool,
}

impl LegacyEntry {
    /// Whether no C# entry exists.
    #[must_use]
    pub const fn is_none(&self) -> bool {
        !(self.priority || self.scheduler || self.normal)
    }

    /// The mode the Rust entry is written in: Priority before Scheduler before Normal, the order the entries are read in.
    #[must_use]
    pub const fn mode(&self) -> Option<StartupMode> {
        if self.priority {
            Some(StartupMode::Priority)
        } else if self.scheduler {
            Some(StartupMode::Scheduler)
        } else if self.normal {
            Some(StartupMode::Normal)
        } else {
            None
        }
    }
}

/// Reads the three C# entries in the order Priority, Scheduler, Normal, before anything is stopped, renamed or written.
///
/// # Errors
/// [`InstallError::StartupUnreadable`] (and the log line `setup startup unreadable entry=`) when a read cannot tell: a startup
/// choice is never lost by taking "cannot tell" for "absent".
pub fn detect_legacy_entry(os: &dyn InstallOs, layout: &Layout) -> Result<LegacyEntry, InstallError> {
    let unreadable = |entry: &'static str, error: String| {
        tracing::warn!(%error, "setup startup unreadable entry={entry}");
        InstallError::StartupUnreadable(entry)
    };
    let priority = os
        .legacy_priority_exists(&launcher_exe(layout))
        .map_err(|error| unreadable("priority", error))?;
    let scheduler = os.legacy_task_exists().map_err(|error| unreadable("task", error))?;
    let normal = os.legacy_run_value_exists().map_err(|error| unreadable("run", error))?;
    Ok(LegacyEntry {
        priority,
        scheduler,
        normal,
    })
}

/// Moves the startup choice of the C# app to the Rust app, pointing at `App\sucrose.exe`. A C# Priority token is replaced first,
/// through the one prompt, so a refused prompt changes nothing; then the Rust entry of the mode is written and every C# Run value
/// or task found is removed.
///
/// # Errors
/// [`InstallError::PermissionRefused`] when the prompt is refused, [`InstallError::Os`] when a step failed.
pub fn convert(os: &dyn InstallOs, layout: &Layout, entry: &LegacyEntry) -> Result<(), InstallError> {
    let Some(mode) = entry.mode() else {
        return Ok(());
    };
    let service = layout.service_exe();
    let failed = |what: &str, error: String| InstallError::Os(format!("{what}: {error}"));
    if entry.priority {
        os.replace_legacy_priority(&helper_exe(layout))
            .map_err(|error| match error {
                ElevateError::UacRefused => InstallError::PermissionRefused,
                other => InstallError::Os(format!("the Windows sign-in setting could not be changed: {other}")),
            })?;
    }
    match mode {
        StartupMode::Scheduler => os
            .enable_task(&service)
            .map_err(|error| failed("the startup task could not be written", error))?,
        StartupMode::Normal => os
            .enable_run_value(&service)
            .map_err(|error| failed("the startup value could not be written", error))?,
        StartupMode::Priority => {}
    }
    if entry.scheduler {
        os.remove_legacy_task()
            .map_err(|error| failed("the classic startup task could not be removed", error))?;
    }
    if entry.normal {
        os.remove_legacy_run_value()
            .map_err(|error| failed("the classic startup value could not be removed", error))?;
    }
    tracing::info!("setup startup converted mode={mode}");
    Ok(())
}
