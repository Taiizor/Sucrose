//! The folders of an install (D-04): `<LocalAppData>\Sucrose` is the root, the program files live in `App\`, and a
//! setup in progress uses `App.new-<id>` (the staging folder) and `App.old-<id>` (the previous program files) beside it.

use std::path::{Path, PathBuf};

use sucrose_platform::PlatformError;
use sucrose_update::package::{MANIFEST_NAME, PackageManifest};

/// The folder of the program files below the root.
pub const APP_FOLDER: &str = "App";
/// The lock file of a running setup below the root; it stays after an install (an empty file the uninstaller removes with the root).
pub const LOCK_FILE: &str = "Setup.lock";
/// The start of the name of a staging folder (the id follows).
pub const STAGING_PREFIX: &str = "App.new-";
/// The start of the name of the previous program files during a swap (the id follows).
pub const OLD_PREFIX: &str = "App.old-";
/// The service program, started after the swap.
pub const SERVICE_EXE: &str = "sucrose.exe";

/// The four programs every package must list at its root: the service, the Portal, the elevated helper and the setup stub
/// without its overlay, so the target of the Uninstall entry exists after every install.
pub const REQUIRED_FILES: [&str; 4] = [
    "sucrose.exe",
    "sucrose-portal.exe",
    "sucrose-elevate.exe",
    "sucrose-setup.exe",
];

/// The 18 program folders of a C# install, directly in the root.
pub const CLASSIC_FOLDERS: [&str; 18] = [
    "Sucrose.Backgroundog",
    "Sucrose.Commandog",
    "Sucrose.Launcher",
    "Sucrose.Live.Aurora",
    "Sucrose.Live.CefSharp",
    "Sucrose.Live.MpvPlayer",
    "Sucrose.Live.Nebula",
    "Sucrose.Live.Vexana",
    "Sucrose.Live.VlcPlayer",
    "Sucrose.Live.WebView",
    "Sucrose.Live.Xavier",
    "Sucrose.Portal",
    "Sucrose.Property",
    "Sucrose.Reportdog",
    "Sucrose.Runtime",
    "Sucrose.Undo",
    "Sucrose.Update",
    "Sucrose.Watchdog",
];

/// The paths of one install root.
#[derive(Debug, Clone)]
pub struct Layout {
    root: PathBuf,
}

impl Layout {
    /// The layout below `root` (a test passes a folder of its own).
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The root of the current user: `<LocalAppData>\Sucrose`.
    ///
    /// # Errors
    /// The OS does not report the known folders.
    pub fn for_current_user() -> Result<Self, PlatformError> {
        Ok(Self::new(
            sucrose_platform::install::install_folders()?
                .local_app_data
                .join("Sucrose"),
        ))
    }

    /// The install root.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The program files: `<root>\App`.
    #[must_use]
    pub fn app(&self) -> PathBuf {
        self.root.join(APP_FOLDER)
    }

    /// The file list of the installed program files: `<root>\App\files.json`.
    #[must_use]
    pub fn manifest_path(&self) -> PathBuf {
        self.app().join(MANIFEST_NAME)
    }

    /// The service program: `<root>\App\sucrose.exe`.
    #[must_use]
    pub fn service_exe(&self) -> PathBuf {
        self.app().join(SERVICE_EXE)
    }

    /// The lock file of a running setup: `<root>\Setup.lock`.
    #[must_use]
    pub fn lock_path(&self) -> PathBuf {
        self.root.join(LOCK_FILE)
    }

    /// The staging folder of the run `id`: `<root>\App.new-<id>`.
    #[must_use]
    pub fn staging(&self, id: &str) -> PathBuf {
        self.root.join(format!("{STAGING_PREFIX}{id}"))
    }

    /// The previous program files of the run `id`: `<root>\App.old-<id>`.
    #[must_use]
    pub fn old(&self, id: &str) -> PathBuf {
        self.root.join(format!("{OLD_PREFIX}{id}"))
    }
}

/// What a root holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installed {
    /// Neither a Rust nor a C# install.
    None,
    /// A Rust install (`App\files.json` reads) of this version.
    Rust {
        /// The version of the file list.
        version: String,
    },
    /// A C# install: any of the 18 program folders of [`CLASSIC_FOLDERS`].
    Classic,
    /// Both.
    Both,
}

/// What the install root `root` holds.
#[must_use]
pub fn detect(root: &Path) -> Installed {
    let rust = std::fs::read(Layout::new(root).manifest_path())
        .ok()
        .and_then(|bytes| PackageManifest::from_json(&bytes).ok())
        .map(|manifest| manifest.version);
    let classic = CLASSIC_FOLDERS.iter().any(|name| root.join(name).is_dir());
    match (rust, classic) {
        (Some(_), true) => Installed::Both,
        (Some(version), false) => Installed::Rust { version },
        (None, true) => Installed::Classic,
        (None, false) => Installed::None,
    }
}
