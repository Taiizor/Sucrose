//! The pages of the setup window (05-88): the state of each page and, in the render functions below, how it is drawn. One page is shown
//! at a time: start, consent, progress, done, error.

use crate::install::Stage;

/// What the start page offers, by what is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartKind {
    /// The classic C# app is installed: setup replaces it.
    Classic {
        /// The version this setup installs.
        version: String,
    },
    /// An older (or newer) Rust install is there: setup updates it.
    Older {
        /// The installed version.
        old: String,
        /// The version this setup installs.
        new: String,
    },
    /// The same version is installed: setup puts its files back.
    Same {
        /// The version.
        version: String,
    },
}

/// The start page: shown only when something is installed already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartPage {
    /// Which of the three variants it is.
    pub kind: StartKind,
    /// Whether the permission notice shows: a classic Priority startup entry exists, so Windows asks once.
    pub permission_notice: bool,
}

/// The consent page: the two switches, both off until the person turns one on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConsentPage {
    /// Automatic Error Reporting.
    pub error_reporting: bool,
    /// Share Usage Statistics.
    pub usage_statistics: bool,
}

/// The progress page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressPage {
    /// The title says Updating (an update started by the updater) instead of Installing.
    pub updating: bool,
    /// The stage the install is in, or none before the first one is reported.
    pub stage: Option<Stage>,
    /// How far the install is, 0 to 100.
    pub percent: u8,
    /// Whether the swap has started: Stop Setup is gone from then on.
    pub swap_started: bool,
}

impl ProgressPage {
    /// The page before the first stage.
    #[must_use]
    pub const fn new(updating: bool) -> Self {
        Self {
            updating,
            stage: None,
            percent: 0,
            swap_started: false,
        }
    }

    /// Whether Stop Setup is offered: only before the swap.
    #[must_use]
    pub const fn offers_stop(&self) -> bool {
        !self.swap_started
    }
}

/// The page of a finished install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DonePage {
    /// The version now installed.
    pub version: String,
    /// What went wrong after the install worked (a shortcut or the Apps and features entry); setup names it, nothing is rolled back.
    pub warnings: Vec<String>,
}

/// Why setup stopped; each variant has its own reason text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The setup file carries no readable package (every dev build).
    Damaged,
    /// Another setup holds the lock.
    AlreadyRunning,
    /// The package lacks a program the install needs.
    Incomplete,
    /// A file of the package is not what its list says.
    Package,
    /// A file or folder operation failed.
    Files,
    /// The running Sucrose could not be closed.
    Processes,
    /// The new version did not start; the previous one was put back.
    RolledBack,
    /// The prompt for the Windows sign-in setting was refused.
    PermissionRefused,
    /// A startup entry of the classic app could not be read.
    StartupUnreadable,
}

impl ErrorKind {
    /// The key of the reason text.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Damaged => "Setup.Error.Damaged",
            Self::AlreadyRunning => "Setup.Error.AlreadyRunning",
            Self::Incomplete => "Setup.Error.Incomplete",
            Self::Package => "Setup.Error.Package",
            Self::Files => "Setup.Error.Files",
            Self::Processes => "Setup.Error.Processes",
            Self::RolledBack => "Setup.Error.RolledBack",
            Self::PermissionRefused => "Setup.Error.PermissionRefused",
            Self::StartupUnreadable => "Setup.Error.StartupUnreadable",
        }
    }
}

/// The error page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorPage {
    /// The reason.
    pub kind: ErrorKind,
    /// The version of the package (or of this setup when the package cannot be read).
    pub version: String,
    /// The architecture of the package.
    pub architecture: String,
    /// The technical text of the error (the entry of a startup failure, the OS error); it goes into Copy Error Details only.
    pub details: String,
}
