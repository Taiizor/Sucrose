//! The real host of the window: the package the setup carries, the install root of the current user, the settings of the data folder
//! and the installed program. Nothing here runs in a test or in the window check of a dev build: a dev build has no package, so
//! the window opens on the error page before any method but [`Host::payload`] is called.

use std::process::Command;

use sucrose_core::paths;
use sucrose_platform::Arch;

use super::{Host, PayloadFacts};
use crate::{
    consent::{self, ConsentChoice},
    install::{self, InstallError, InstallOs as _, InstallReport, RealOs, Stage},
    layout::{self, Installed, Layout},
    payload::{self, PayloadError},
    prereq, startup,
};

/// The host on this computer.
#[derive(Debug, Default)]
pub struct RealHost {
    os: RealOs,
}

impl RealHost {
    /// A host with no service started yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The install root of the current user; asked only after the package was checked.
    fn layout() -> Result<Layout, String> {
        Layout::for_current_user().map_err(|error| error.to_string())
    }
}

impl Host for RealHost {
    fn payload(&self) -> Result<PayloadFacts, String> {
        let package = payload::open_own().map_err(|error| error.to_string())?;
        let manifest = package.manifest();
        Ok(PayloadFacts {
            version: manifest.version.clone(),
            arch: manifest.arch.clone(),
        })
    }

    fn installed(&self) -> Installed {
        Self::layout().map_or(Installed::None, |layout| layout::detect(layout.root()))
    }

    fn classic_priority(&self) -> bool {
        Self::layout().is_ok_and(|layout| {
            self.os
                .legacy_priority_exists(&startup::launcher_exe(&layout))
                .unwrap_or(false)
        })
    }

    fn runtime_missing(&self) -> bool {
        // The setup is built for the processor it runs on, and so is the package it carries.
        self.os
            .runtime()
            .is_some_and(|check| prereq::runtime_missing(Arch::current(), check))
    }

    fn consent_answered(&self) -> bool {
        paths::data_dir().is_some_and(|data| consent::already_answered(&data, paths::legacy_data_dir().as_deref()))
    }

    fn install(&self, progress: &mut dyn FnMut(Stage)) -> Result<InstallReport, InstallError> {
        let layout = Self::layout().map_err(InstallError::Os)?;
        let mut package = payload::open_own().map_err(|error| match error {
            PayloadError::Package(error) => InstallError::Package(error),
            PayloadError::Open(source) => InstallError::Io {
                action: "cannot open the setup file".to_owned(),
                source,
            },
        })?;
        install::run_install(&layout, &mut package, &self.os, progress)
    }

    fn store_consent(&self, choice: ConsentChoice) -> Result<(), String> {
        let data = paths::data_dir().ok_or_else(|| "the OS reports no data folder".to_owned())?;
        consent::store(&data, paths::legacy_data_dir().as_deref(), choice).map_err(|error| error.to_string())
    }

    fn start_sucrose(&self) -> Result<(), String> {
        let layout = Self::layout()?;
        let mut command = Command::new(layout.service_exe());
        command.current_dir(layout.app());
        sucrose_platform::spawn_detached(&mut command)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn sucrose_running(&self) -> bool {
        let layout = match Self::layout() {
            Ok(layout) => layout,
            Err(error) => {
                tracing::warn!(%error, "setup cannot find the install folder, it counts Sucrose as running");
                return true;
            }
        };
        match self.os.processes_under(&layout.app()) {
            Ok(pids) => !pids.is_empty(),
            Err(error) => {
                tracing::warn!(%error, "setup cannot list the processes of the App folder, it counts Sucrose as running");
                true
            }
        }
    }
}
