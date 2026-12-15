//! The Visual C++ runtime stage of the setup (SVC-04, D-028 amended by 05-89): `sucrose.exe` and the Portal import
//! `VCRUNTIME140.dll` and cannot start without the Microsoft Visual C++ Redistributable of their architecture, while the setup
//! (built with a static runtime) can. Before anything is closed or swapped the setup looks at the runtime with the rule the service
//! uses for CEF ([`sucrose_engine::prereq`]: installed and at least `VC_REDIST_MIN`) and installs it the way the Portal's
//! prerequisite dialog does: the Microsoft download over https with a size cap, the Microsoft Corporation signature check, the OS's
//! own prompt, the accepted exit codes, then the rule again. A file whose signature does not check out is never run and the
//! downloaded file is deleted on every path.
//!
//! The network, the signature check and the installer are behind [`RuntimeCheck`], so the order and the cleanup are tested with
//! fakes; [`SystemRuntime`] is the real thing. Every OS call goes through `sucrose_platform`.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{OnceLock, atomic::AtomicBool},
};

use sucrose_engine::prereq::{ACCEPTED_EXIT_CODES, VC_REDIST_ARGS, VC_REDIST_MIN, vc_redist_url, version_at_least};
use sucrose_platform::{Arch, PlatformError, VcRedist};

/// The most bytes the runtime download may have (the bootstrapper is about 25 MiB; the same cap as the service's prerequisite
/// dialog).
pub const MAX_INSTALLER_BYTES: u64 = 128 << 20;

/// What the runtime is on this machine, by the rule the service uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeState {
    /// The OS needs no such runtime (it answers nothing about one).
    NotNeeded,
    /// Installed and at least [`VC_REDIST_MIN`]; the version as the OS spells it.
    Present(String),
    /// Missing, or older than [`VC_REDIST_MIN`].
    Missing,
}

impl RuntimeState {
    /// The state for what the OS listed (`None`: the OS has no such prerequisite).
    #[must_use]
    pub fn of(found: Option<&VcRedist>) -> Self {
        match found {
            None => Self::NotNeeded,
            Some(found) if found.installed && version_at_least(&found.version, VC_REDIST_MIN) => {
                Self::Present(found.version.clone())
            }
            Some(_) => Self::Missing,
        }
    }
}

/// Why the installer could not be run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// Windows did not start it: the prompt was refused, or the shell could not launch it.
    Refused,
    /// It started but did not finish its work (the text is for the log and the details).
    Failed(String),
}

/// Why the runtime could not be installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeError {
    /// Windows did not allow the installer to run.
    Refused,
    /// The download, the signature, the installer or the check afterwards failed.
    Failed(String),
}

/// The steps of the stage that touch the outside world.
pub trait RuntimeCheck {
    /// The Visual C++ Redistributable of `arch` as the OS lists it (x86 from the 32-bit view), `None` where the OS needs none.
    fn installed(&self, arch: Arch) -> Option<VcRedist>;

    /// Downloads `url` to `dest`.
    ///
    /// # Errors
    /// The download failed (the text is for the log).
    fn download(&self, url: &str, dest: &Path) -> Result<(), String>;

    /// Checks that `path` is signed by Microsoft. `Err` means: do not run it.
    ///
    /// # Errors
    /// The signature is not Microsoft's or cannot be checked.
    fn verify(&self, path: &Path) -> Result<(), String>;

    /// Runs the installer with `args` (Windows shows its own prompt) and returns its exit code.
    ///
    /// # Errors
    /// [`RunError::Refused`] when Windows did not start it.
    fn run(&self, path: &Path, args: &str) -> Result<i32, RunError>;
}

/// The architecture a package names (`x64`, `x86`, `ARM64`).
#[must_use]
pub fn arch_of(name: &str) -> Option<Arch> {
    match name.to_ascii_lowercase().as_str() {
        "x86" => Some(Arch::X86),
        "x64" => Some(Arch::X64),
        "arm64" => Some(Arch::Arm64),
        _ => None,
    }
}

/// Whether the runtime has to be installed now: what the start page announces.
#[must_use]
pub fn runtime_missing(arch: Arch, check: &dyn RuntimeCheck) -> bool {
    RuntimeState::of(check.installed(arch).as_ref()) == RuntimeState::Missing
}

/// A folder of the download that is removed when it goes out of scope, on every path.
struct Work(PathBuf);

impl Drop for Work {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            tracing::warn!(%error, "setup could not remove the runtime download folder");
        }
    }
}

/// Makes sure the runtime is there. A present runtime (or an OS that needs none) returns at once and logs
/// `setup runtime present version=`; a missing one calls `on_install` (the stage is entered), downloads into the new folder
/// `work`, checks the Microsoft signature, runs the installer with [`VC_REDIST_ARGS`], accepts [`ACCEPTED_EXIT_CODES`], deletes
/// the file and looks again.
///
/// # Errors
/// [`RuntimeError::Refused`] when Windows did not allow the installer, [`RuntimeError::Failed`] for everything else; the reason is
/// also logged as `setup runtime failed reason=`.
pub fn ensure_runtime(
    arch: Arch,
    check: &dyn RuntimeCheck,
    work: &Path,
    on_install: &mut dyn FnMut(),
) -> Result<(), RuntimeError> {
    match RuntimeState::of(check.installed(arch).as_ref()) {
        RuntimeState::Present(version) => {
            tracing::info!("setup runtime present version={version}");
            return Ok(());
        }
        RuntimeState::NotNeeded => {
            tracing::info!("setup runtime not needed");
            return Ok(());
        }
        RuntimeState::Missing => {}
    }
    on_install();
    let result = install_runtime(arch, check, work);
    match &result {
        Ok(()) => tracing::info!("setup runtime installed"),
        Err(RuntimeError::Refused) => tracing::warn!("setup runtime failed reason=windows did not allow the installer"),
        Err(RuntimeError::Failed(reason)) => tracing::warn!("setup runtime failed reason={reason}"),
    }
    result
}

fn failed(reason: impl Into<String>) -> RuntimeError {
    RuntimeError::Failed(reason.into())
}

fn install_runtime(arch: Arch, check: &dyn RuntimeCheck, work: &Path) -> Result<(), RuntimeError> {
    let url = vc_redist_url(arch).ok_or_else(|| failed("no download is known for this processor"))?;
    fs::create_dir(work).map_err(|error| failed(format!("the download folder could not be created: {error}")))?;
    let work = Work(work.to_path_buf());
    let file = work.0.join("vc_redist.exe");
    check
        .download(&url, &file)
        .map_err(|reason| failed(format!("the download failed: {reason}")))?;
    check
        .verify(&file)
        .map_err(|reason| failed(format!("the installer is not signed by Microsoft: {reason}")))?;
    let outcome = check.run(&file, VC_REDIST_ARGS);
    drop(work);
    match outcome {
        Ok(code) if ACCEPTED_EXIT_CODES.contains(&code) => {}
        Ok(code) => return Err(failed(format!("the installer ended with exit code {code}"))),
        Err(RunError::Refused) => return Err(RuntimeError::Refused),
        Err(RunError::Failed(reason)) => return Err(failed(format!("the installer did not run: {reason}"))),
    }
    if RuntimeState::of(check.installed(arch).as_ref()) == RuntimeState::Missing {
        return Err(failed("the installer ended but the runtime is still missing"));
    }
    Ok(())
}

/// The real steps: the shared client of `sucrose-http` (validated TLS, https only, SEC-01, created at the first download), the
/// platform's registry read, signature check and shell launch.
#[derive(Debug, Default)]
pub struct SystemRuntime {
    client: OnceLock<sucrose_http::Client>,
}

impl SystemRuntime {
    /// The real steps, with no connection made yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl RuntimeCheck for SystemRuntime {
    fn installed(&self, arch: Arch) -> Option<VcRedist> {
        sucrose_platform::current().vc_redist(arch)
    }

    fn download(&self, url: &str, dest: &Path) -> Result<(), String> {
        // https_only also refuses a redirect to plain http; the signature check, not the address, is the authority.
        let client = self.client.get_or_init(|| sucrose_http::Client::new(None));
        client
            .download_to(url, dest, MAX_INSTALLER_BYTES, &AtomicBool::new(false), &mut |_, _| {})
            .map_err(|error| error.to_string())
    }

    fn verify(&self, path: &Path) -> Result<(), String> {
        sucrose_platform::current()
            .verify_microsoft_signature(path)
            .map(|signer| tracing::info!(signer = signer.subject, "the runtime installer is signed by Microsoft"))
            .map_err(|error| error.to_string())
    }

    fn run(&self, path: &Path, args: &str) -> Result<i32, RunError> {
        sucrose_platform::current()
            .run_installer(path, args)
            .map_err(|error| match error {
                // The shell did not start it: the prompt was refused or the launch failed.
                PlatformError::Os {
                    context: "starting the installer",
                    ..
                } => RunError::Refused,
                other => RunError::Failed(other.to_string()),
            })
    }
}
