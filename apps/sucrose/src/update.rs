//! The update module of the service (SVC-03, SVC-06): the check for updates and its Update post.
//!
//! The module exists only while a check runs (D-008): `PortalRequest::CheckForUpdates` starts one thread, which tells the Portal
//! where the check is ([`UpdateReport::State`]), asks the service loop to save `Update.Time` ([`UpdateReport::SaveTime`]; the loop is
//! the only settings writer, D-032), sends the legacy Update post when the person answered the data question and allowed
//! statistics (D-42), reads the release list and chooses with [`sucrose_update::release::choose`]. When a release is found the same
//! thread clears the bundle folder, reads and checks the `.sig` file, downloads the package resumably within the limit and verifies it
//! ([`sucrose_update::verify`], then the Authenticode publisher); a package that fails is deleted (D-11). Then the thread ends.
//!
//! The two things that leave the machine are behind traits ([`UpdateSink`], [`ReleaseSource`]) so tests never touch a network;
//! only [`UpdateDeps::product`] builds the real ones, and only the service calls it. No line here names the installation ID.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, SystemTime},
};

use sucrose_config::model::Settings;
use sucrose_core::{
    paths::cache_dir,
    settings::{UpdateAutoType, UpdateChannelType, UpdateExtensionType},
    version::{LegacyVersion, app_version},
};
use sucrose_http::{
    Client, ErrorKind, HttpError,
    soferity::{DownloadPostError, UpdateTelemetry, post_update},
};
use sucrose_ipc::portal::{PortalEvent, PortalPage, UpdateFailure, UpdateStage, UpdateView};
use sucrose_platform::{PlatformError, TrustError, local_date_time};
use sucrose_update::{
    keys::{self, TrustedKey},
    naming::{ArchToken, Extension, release_text, this_build_arch},
    release::{Asset, Channel, Choice, choose, parse_releases},
    verify,
};

use crate::{
    governor::storage_bytes,
    modules::{module_off, start_module},
    privacy,
    settings_host::SettingsHost,
    telemetry::writes_base,
};

/// The name of the module in the log.
pub const MODULE: &str = "update";

/// The most bytes of the release list that are read (the live list of six releases is about 22 KiB).
const RELEASE_CAP: u64 = 4 * 1024 * 1024;

/// The most bytes of a `.sig` file that are read, the same cap as the release list.
const SIGNATURE_CAP: u64 = 4 * 1024 * 1024;

/// The folder of the downloaded packages inside the cache folder (legacy `Cache/Bundle`); it is cleared when a check finds a release.
pub const BUNDLE_DIR: &str = "Bundle";

/// A download that receives no byte for this long fails as stalled (legacy stall watchdog).
const STALL_AFTER: Duration = Duration::from_secs(5);

/// The one publisher an update package may be signed by when Windows trusts its Authenticode signature (D-11, D-14).
pub const EXPECTED_PUBLISHER: &str = "SignPath Foundation";

/// The Authenticode read of the module. The seam the tests fake.
pub trait PublisherCheck: Send {
    /// The leaf signer of `path` when the OS trusts its signature, see `Platform::authenticode_publisher`.
    fn publisher(&self, path: &std::path::Path) -> Result<Option<String>, TrustError>;
}

/// The real check: the platform's own.
struct PlatformPublisher;

impl PublisherCheck for PlatformPublisher {
    fn publisher(&self, path: &std::path::Path) -> Result<Option<String>, TrustError> {
        sucrose_platform::current().authenticode_publisher(path)
    }
}

/// The address the release list and the packages are read from: Soferity, or with the `update-trial` feature (verification only, built
/// into `target/update-trial` for the Sandbox trial) the local fixture server of `cargo xtask serve-update`.
pub const fn release_base() -> &'static str {
    #[cfg(feature = "update-trial")]
    {
        "http://127.0.0.1:8787"
    }
    #[cfg(not(feature = "update-trial"))]
    {
        sucrose_store::SOFERITY
    }
}

/// The keys the product trusts for an update signature: `keys::RELEASE_KEYS` in every build, whatever features the workspace enables
/// (D-11, T-05-221); only the `update-trial` build (verification only, 05-93) trusts the committed test key pair instead. Unit tests
/// of the default build also build a module with another set.
pub fn trusted_keys() -> &'static [TrustedKey] {
    #[cfg(feature = "update-trial")]
    {
        &*keys::TEST_KEYS
    }
    #[cfg(not(feature = "update-trial"))]
    {
        keys::RELEASE_KEYS
    }
}

/// The client of the checks: the shared product client, or with `update-trial` the one that talks plain http to [`release_base`] only.
fn update_client(user_agent: &str) -> Client {
    #[cfg(feature = "update-trial")]
    {
        Client::for_test_with_user_agent(release_base(), Some(user_agent))
    }
    #[cfg(not(feature = "update-trial"))]
    {
        Client::new(Some(user_agent))
    }
}

/// The bytes a second the download may use: `LimitValue` times its `LimitType` unit with base 1024 (legacy `GetLimit`), the integer
/// part only. `None` means no limit: a value of 0, a limit of less than one byte (1 to 7 Bit) or one that does not fit an `i64`
/// (legacy: the overflow is caught and gives 0).
pub fn limit_bytes(value: u32, unit: &str) -> Option<u64> {
    let bytes = storage_bytes(value, unit).trunc();
    // 2^63 as a float is exact: anything from it on does not fit an i64.
    if bytes < 1.0 || bytes >= 9_223_372_036_854_775_808.0 {
        return None;
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the range was checked above"
    )]
    Some(bytes as u64)
}

/// Why a check runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckKind {
    /// The person asked for it: the Portal's Check for Updates or the tray item.
    Manual,
    /// The service started it by itself: the check at start while `Update.Auto` is on.
    Automatic,
}

impl CheckKind {
    /// The `UpdateAutoType` name the Update post carries (legacy `StepNetwork`): `Visible` for a check the person asked for, the
    /// stored mode for an automatic one.
    fn post_name(self, snapshot: &Snapshot) -> &'static str {
        match self {
            Self::Manual => UpdateAutoType::Visible.legacy_name(),
            Self::Automatic => snapshot.auto_type.legacy_name(),
        }
    }

    /// The word of the log line.
    const fn log_name(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Automatic => "automatic",
        }
    }

    /// Whether the person asked for the check.
    const fn manual(self) -> bool {
        matches!(self, Self::Manual)
    }
}

/// The installer process the service started: all the service asks of it is whether it still runs (05-103).
pub trait InstallerProcess: Send {
    /// `Ok(None)` while the process runs; `Ok(Some(code))` once it ended, `code` being `None` when the OS gives none.
    fn try_wait(&mut self) -> std::io::Result<Option<Option<i32>>>;
}

/// Starts the installer the update downloaded. The seam the tests fake: no test starts a real installer.
pub trait InstallerRunner: Send {
    /// Starts `installer` detached with `args`, working in `folder`, and returns the process to watch.
    fn start(
        &self,
        installer: &std::path::Path,
        args: &[&str],
        folder: &std::path::Path,
    ) -> std::io::Result<Box<dyn InstallerProcess>>;
}

/// The real runner: the installer is started detached, so it outlives the service when the setup closes it.
struct DetachedRunner;

/// The child the real runner started.
struct DetachedProcess(std::process::Child);

impl InstallerProcess for DetachedProcess {
    fn try_wait(&mut self) -> std::io::Result<Option<Option<i32>>> {
        self.0.try_wait().map(|status| status.map(|status| status.code()))
    }
}

impl InstallerRunner for DetachedRunner {
    fn start(
        &self,
        installer: &std::path::Path,
        args: &[&str],
        folder: &std::path::Path,
    ) -> std::io::Result<Box<dyn InstallerProcess>> {
        let mut command = std::process::Command::new(installer);
        command.args(args).current_dir(folder);
        sucrose_platform::spawn_detached(&mut command)
            .map(|child| Box::new(DetachedProcess(child)) as Box<dyn InstallerProcess>)
    }
}

/// How often the update thread asks whether the installer it started still runs.
const INSTALLER_POLL: Duration = Duration::from_millis(250);

/// The arguments the installer gets: `--update` (it shows its progress page), and `-s` too for Completely Invisible (legacy `/s`).
pub fn installer_args(mode: UpdateAutoType) -> &'static [&'static str] {
    match mode {
        UpdateAutoType::CompleteSilent => &["--update", "-s"],
        UpdateAutoType::Visible | UpdateAutoType::SemiSilent | UpdateAutoType::UpdateSilent => &["--update"],
    }
}

/// How far a check is, for the question whether the Update window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The check started.
    Started,
    /// An update was found (it downloads, is checked and installs from here on).
    Found,
    /// Nothing newer exists.
    UpToDate,
    /// The check ended in an error.
    Failed,
}

/// Whether the Update window shows at `outcome` of a check of `kind` made in `mode` (UI-SPEC "Update window"): a check the person
/// asked for always does; of an automatic one Visible shows it from the start and Sometimes Visible when an update is found, the two
/// invisible modes never, and no automatic check shows its error.
pub fn shows_window(kind: CheckKind, mode: UpdateAutoType, outcome: Outcome) -> bool {
    if kind.manual() {
        return true;
    }
    match (mode, outcome) {
        (_, Outcome::Failed) => false,
        (UpdateAutoType::Visible, _) => true,
        (UpdateAutoType::SemiSilent, Outcome::Found) => true,
        _ => false,
    }
}

/// What the service does with the Update window when a state arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowStep {
    /// Nothing.
    None,
    /// The window is to be shown now.
    Raise,
    /// An automatic check failed after its window was shown: no error is shown, the window the service started closes.
    Withdraw,
}

/// Remembers whether the window was shown for the check that runs, so a check raises it once.
#[derive(Debug, Default)]
pub struct WindowGate {
    raised: bool,
    /// The Portal asked for the check that starts next: its own dialog is the window.
    asked: bool,
}

impl WindowGate {
    /// A Portal asked for a check (About's Check for Updates, Try Again, a launcher's Focus on the Update page while no check runs, or a
    /// compact window started by hand): it shows the dialog itself, so the service raises no window for this check.
    pub fn asked(&mut self) {
        self.asked = true;
        self.raised = true;
    }

    /// What to do with the window for `view`, a state of a check made in `mode`.
    pub fn on_state(&mut self, view: &UpdateView, mode: UpdateAutoType) -> WindowStep {
        let outcome = match view.stage {
            UpdateStage::Checking => {
                // A new check: the window of the one before is none of its business.
                self.raised = std::mem::take(&mut self.asked);
                Outcome::Started
            }
            UpdateStage::Found | UpdateStage::Downloading | UpdateStage::Verifying | UpdateStage::Installing => {
                Outcome::Found
            }
            UpdateStage::UpToDate => Outcome::UpToDate,
            UpdateStage::Failed => Outcome::Failed,
        };
        let kind = if view.manual {
            CheckKind::Manual
        } else {
            CheckKind::Automatic
        };
        if !self.raised && shows_window(kind, mode, outcome) {
            self.raised = true;
            WindowStep::Raise
        } else if self.raised && outcome == Outcome::Failed && !view.manual {
            WindowStep::Withdraw
        } else {
            WindowStep::None
        }
    }
}

/// The write of the module: the Update post. The seam the tests fake.
pub trait UpdateSink: Send {
    /// One Update post for the installation `identity`; the status the server answered.
    fn post_update(&mut self, identity: &str, payload: &UpdateTelemetry) -> Result<u16, DownloadPostError>;
}

/// The read of the module: the release list. The seam the tests fake.
pub trait ReleaseSource: Send {
    /// The bytes of `GET <SOFERITY>/v8/Kernel/Release`.
    fn fetch(&mut self) -> Result<Vec<u8>, HttpError>;
}

/// The real sink: the Update post goes to [`writes_base`], so the crash-test build's closed address holds here too.
struct HttpUpdateSink {
    client: Client,
}

impl UpdateSink for HttpUpdateSink {
    fn post_update(&mut self, identity: &str, payload: &UpdateTelemetry) -> Result<u16, DownloadPostError> {
        post_update(&self.client, writes_base(), identity, payload)
    }
}

/// The real source: a read of the live release list (reads are allowed in every build).
struct HttpReleaseSource {
    client: Client,
    /// Where the list is read from: [`release_base`] in the product.
    base: String,
}

impl ReleaseSource for HttpReleaseSource {
    fn fetch(&mut self) -> Result<Vec<u8>, HttpError> {
        let url = format!("{}/v8/Kernel/Release", self.base);
        self.client.get_bytes(&url, RELEASE_CAP)
    }
}

/// What a check talks to.
pub struct UpdateDeps {
    /// Where the Update post goes.
    pub sink: Box<dyn UpdateSink>,
    /// Where the release list comes from.
    pub source: Box<dyn ReleaseSource>,
    /// The client of the `.sig` and package downloads.
    pub client: Client,
    /// The folder of the downloaded packages (`<data>/Cache/Bundle` in the product); `None` when the OS has no data folder.
    pub bundle_root: Option<PathBuf>,
    /// The keys an update signature must be signed with.
    pub keys: &'static [TrustedKey],
    /// The Authenticode read of the file that will run.
    pub publisher: Box<dyn PublisherCheck>,
    /// Starts the installer of a verified package.
    pub runner: Box<dyn InstallerRunner>,
}

impl UpdateDeps {
    /// The real sink and source of the product; `user_agent` is `General.UserAgent`. Only the service calls it.
    pub fn product(user_agent: &str) -> Self {
        let client = update_client(user_agent);
        Self::http(release_base(), client, cache_dir().map(|dir| dir.join(BUNDLE_DIR)))
    }

    /// The real sink, source, publisher check and runner over `client`, reading the list from `base` into `bundle_root`, verified with
    /// [`trusted_keys`]. [`UpdateDeps::product`] is its one caller in the service; the trial test calls it with a fixture server's address.
    fn http(base: &str, client: Client, bundle_root: Option<PathBuf>) -> Self {
        Self {
            sink: Box::new(HttpUpdateSink { client: client.clone() }),
            source: Box::new(HttpReleaseSource {
                client: client.clone(),
                base: base.to_owned(),
            }),
            client,
            bundle_root,
            keys: trusted_keys(),
            publisher: Box::new(PlatformPublisher),
            runner: Box::new(DetachedRunner),
        }
    }
}

/// What a check reads from the settings when it starts: a copy, so the thread never touches the settings.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// `General.InstallationId`; never logged.
    pub identity: String,
    /// Whether the Update post may be sent ([`privacy::may_send_statistics`]).
    pub may_post: bool,
    /// `Update.ChannelType`.
    pub channel: Channel,
    /// `Update.ExtensionType`.
    pub extension: Extension,
    /// The architecture of this build; `None` when no package exists for it.
    pub arch: Option<ArchToken>,
    /// The version this build runs.
    pub running: LegacyVersion,
    /// The download limit in bytes a second when the check starts ([`limit_bytes`]).
    pub limit: Option<u64>,
    /// `Update.AutoType`: what an automatic check shows, the name its Update post carries and the installer's arguments.
    pub auto_type: UpdateAutoType,
}

impl Snapshot {
    /// What the check reads of `settings`.
    pub fn of(settings: &Settings) -> Self {
        Self {
            identity: settings.general.installation_id.clone(),
            may_post: privacy::may_send_statistics(settings),
            channel: match settings.update.channel_type {
                UpdateChannelType::Release => Channel::Release,
                UpdateChannelType::PreRelease => Channel::PreRelease,
            },
            extension: match settings.update.extension_type {
                UpdateExtensionType::Executable => Extension::Executable,
                UpdateExtensionType::Compressed => Extension::Compressed,
            },
            arch: this_build_arch(),
            running: app_version(),
            limit: limit_bytes(settings.update.limit_value, &settings.update.limit_type),
            auto_type: settings.update.auto_type,
        }
    }
}

/// What the thread of a check tells the service loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateReport {
    /// The check is at this stage: the loop sends it to the Portal.
    State(UpdateView),
    /// The check started now: the loop saves this text as `Update.Time`.
    SaveTime(String),
    /// A package is downloading (`true`) or no longer is (`false`): the loop saves it as `Update.State`.
    SetState(bool),
}

/// Where the thread of a check puts its reports (the service sends them to its loop).
pub type Report = Arc<dyn Fn(UpdateReport) + Send + Sync>;

/// What the service tells a check that runs: stop, and the limit it reads again every second.
#[derive(Clone, Default)]
struct Control {
    cancel: Arc<AtomicBool>,
    /// Whether the person asked for the check that runs (an automatic one turns manual when they ask during it).
    manual: Arc<AtomicBool>,
    /// The bytes a second, 0 for no limit.
    limit: Arc<AtomicU64>,
}

impl Control {
    fn limit(&self) -> Option<u64> {
        Some(self.limit.load(Ordering::Relaxed)).filter(|limit| *limit > 0)
    }

    /// Whether the person asked for the check that runs.
    fn manual(&self) -> bool {
        self.manual.load(Ordering::Relaxed)
    }
}

/// The update module: it holds nothing while no check runs.
#[derive(Default)]
pub struct UpdateModule {
    running: Arc<AtomicBool>,
    control: Control,
}

impl UpdateModule {
    /// A module with no check running.
    pub fn new() -> Self {
        Self::default()
    }

    /// Ends the download of the check that runs (`StopUpdate`); with no check running it does nothing.
    pub fn stop(&self) {
        if self.running.load(Ordering::Acquire) {
            self.control.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// The limit a download that runs reads again within a second (`None`: no limit).
    pub fn set_limit(&self, limit: Option<u64>) {
        self.control.limit.store(limit.unwrap_or(0), Ordering::Relaxed);
    }

    /// Starts a check on a thread of its own; returns `false` when one runs already (it answers both, the log says so) or the
    /// thread could not be created.
    pub fn start(&mut self, kind: CheckKind, snapshot: Snapshot, deps: UpdateDeps, report: Report) -> bool {
        if self.running.swap(true, Ordering::AcqRel) {
            // One module at a time. A request of the person's own turns the check that runs into one they asked for, so its next
            // state shows the window and its errors; an automatic request is dropped.
            if kind.manual() {
                self.control.manual.store(true, Ordering::Relaxed);
            }
            tracing::info!(manual = kind.manual(), "update check already running");
            return false;
        }
        self.control.manual.store(kind.manual(), Ordering::Relaxed);
        self.control.cancel.store(false, Ordering::SeqCst);
        self.set_limit(snapshot.limit);
        let guard = RunGuard(Arc::clone(&self.running));
        let control = self.control.clone();
        let started = start_module(MODULE, true, move || {
            thread::Builder::new()
                .name("update".to_owned())
                .spawn(move || run_check(kind, &snapshot, deps, &*report, &control, guard))
                .map(drop)
                .map_err(|error| PlatformError::Failed {
                    context: "update thread",
                    message: error.to_string(),
                })
        });
        started.is_some()
    }
}

/// Clears the running flag when it is dropped, also when the thread ends early or panics.
struct RunGuard(Arc<AtomicBool>);

impl Drop for RunGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn view(stage: UpdateStage, version: Option<String>, failure: Option<UpdateFailure>, manual: bool) -> UpdateView {
    UpdateView {
        stage,
        version,
        done: 0,
        total: 0,
        failure,
        manual,
    }
}

/// The body of the thread.
fn run_check(
    kind: CheckKind,
    snapshot: &Snapshot,
    mut deps: UpdateDeps,
    report: &dyn Fn(UpdateReport),
    control: &Control,
    guard: RunGuard,
) {
    tracing::info!(kind = kind.log_name(), "update check started");
    report(UpdateReport::State(view(
        UpdateStage::Checking,
        None,
        None,
        control.manual(),
    )));
    match check_time() {
        Some(time) => report(UpdateReport::SaveTime(time)),
        None => tracing::warn!("the time of the check cannot be shown, Update.Time is left as it is"),
    }
    let end = check(kind, snapshot, &mut deps, report, control);
    tracing::info!(result = %end.log_text(), "update check");
    if let Ended::Verified(version, file) = &end {
        hand_over(version, file, (snapshot, &deps), report, control, guard);
        return;
    }
    // The module is off before its last word, so a Portal that sees the answer can ask again at once.
    drop(guard);
    module_off(MODULE);
    report(UpdateReport::State(end.into_view(control.manual())));
}

/// Starts the installer of the package that every check accepted (D-11): the one place that reaches the runner, and only with a
/// `Verified` package. The service stays: the setup asks it to close at its own Closing stage (`Launch::CloseForUpdate`, 05-103,
/// 05-104), and an installer that ends before that leaves Sucrose running with the update shown as failed (G-05-11a). The thread
/// watches the installer and holds the run guard meanwhile, so no second check starts; nobody joins it.
fn hand_over(
    version: &LegacyVersion,
    file: &std::path::Path,
    (snapshot, deps): (&Snapshot, &UpdateDeps),
    report: &dyn Fn(UpdateReport),
    control: &Control,
    guard: RunGuard,
) {
    report(UpdateReport::State(view(
        UpdateStage::Installing,
        Some(version.to_string()),
        None,
        control.manual(),
    )));
    // A check the person asked for installs with the installer's own progress page, whatever the stored mode says.
    let mode = if control.manual() {
        UpdateAutoType::Visible
    } else {
        snapshot.auto_type
    };
    let args = installer_args(mode);
    let started = match file.parent() {
        Some(folder) => deps.runner.start(file, args, folder),
        None => Err(std::io::Error::other("the installer has no folder")),
    };
    let failed = |report: &dyn Fn(UpdateReport)| {
        report(UpdateReport::State(view(
            UpdateStage::Failed,
            None,
            Some(UpdateFailure::InstallerNotStarted),
            control.manual(),
        )));
    };
    match started {
        Ok(mut process) => {
            tracing::info!(args = %args.join(" "), "update installer started");
            let code = loop {
                thread::sleep(INSTALLER_POLL);
                match process.try_wait() {
                    Ok(None) => {}
                    Ok(Some(code)) => break code,
                    Err(error) => {
                        tracing::warn!(%error, "cannot ask whether the update installer still runs");
                        break None;
                    }
                }
            };
            tracing::warn!(code = ?code, "the update installer ended before it closed Sucrose");
            drop(guard);
            module_off(MODULE);
            failed(report);
        }
        Err(error) => {
            drop(guard);
            module_off(MODULE);
            tracing::warn!(%error, "update installer failed");
            failed(report);
        }
    }
}

/// How a check ended.
enum Ended {
    UpToDate(LegacyVersion),
    /// The package of this release is downloaded and every check accepted it: the file that will run, in the bundle folder.
    Verified(LegacyVersion, PathBuf),
    Failed(UpdateFailure),
}

impl Ended {
    fn log_text(&self) -> String {
        match self {
            Self::UpToDate(version) => format!("up-to-date {version}"),
            Self::Verified(version, _) => format!("verified {version}"),
            Self::Failed(failure) => format!("failed {failure:?}"),
        }
    }

    fn into_view(self, manual: bool) -> UpdateView {
        match self {
            Self::UpToDate(version) => view(UpdateStage::UpToDate, Some(version.to_string()), None, manual),
            Self::Verified(version, _) => view(UpdateStage::Verifying, Some(version.to_string()), None, manual),
            Self::Failed(failure) => view(UpdateStage::Failed, None, Some(failure), manual),
        }
    }
}

/// The check itself: the Update post (once, when allowed), then the read and the choice.
fn check(
    kind: CheckKind,
    snapshot: &Snapshot,
    deps: &mut UpdateDeps,
    report: &dyn Fn(UpdateReport),
    control: &Control,
) -> Ended {
    // A build for an architecture without a package can never install an update: nothing is posted or read.
    let Some(arch) = snapshot.arch else {
        return Ended::Failed(UpdateFailure::NoInstallerForArch);
    };
    post(kind, snapshot, deps.sink.as_mut());
    let bytes = match deps.source.fetch() {
        Ok(bytes) => bytes,
        Err(error) => {
            tracing::warn!(%error, "the release list was not read");
            return Ended::Failed(UpdateFailure::NoConnection);
        }
    };
    let list = match parse_releases(&bytes) {
        Ok(list) => list,
        Err(error) => {
            tracing::warn!(%error, "the release list cannot be read");
            return Ended::Failed(UpdateFailure::ReleasesUnreadable);
        }
    };
    match choose(&list, snapshot.channel, snapshot.running, arch, snapshot.extension) {
        Choice::UpToDate => Ended::UpToDate(snapshot.running),
        Choice::Update {
            version,
            installer,
            signature,
        } => {
            report(UpdateReport::State(view(
                UpdateStage::Found,
                Some(version.to_string()),
                None,
                control.manual(),
            )));
            download(arch, deps, version, (&installer, &signature), report, control)
        }
        Choice::NoAssetForArch => Ended::Failed(UpdateFailure::NoInstallerForArch),
    }
}

/// The folder a package is downloaded into: a new folder named by the clock and the process, inside the cleared bundle folder.
fn prepare_folder(root: &std::path::Path) -> std::io::Result<PathBuf> {
    // Step 1 of the legacy update: whatever an earlier check left in the bundle folder goes.
    match std::fs::remove_dir_all(root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let folder = root.join(format!("{nanos:x}-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// The download and the checks of a release that was found: the files are kept only when every check accepted them (D-11).
fn download(
    arch: ArchToken,
    deps: &UpdateDeps,
    version: LegacyVersion,
    (installer, signature): (&Asset, &Asset),
    report: &dyn Fn(UpdateReport),
    control: &Control,
) -> Ended {
    let Some(release) = release_text(version) else {
        return Ended::Failed(UpdateFailure::ReleasesUnreadable);
    };
    let Some(root) = deps.bundle_root.as_deref() else {
        tracing::warn!("the update has no folder to download into");
        return Ended::Failed(UpdateFailure::TemporaryFolder);
    };
    let folder = match prepare_folder(root) {
        Ok(folder) => folder,
        Err(error) => {
            tracing::warn!(%error, "the update folder cannot be prepared");
            return Ended::Failed(UpdateFailure::TemporaryFolder);
        }
    };
    let ended = fetch_and_verify(
        arch,
        deps,
        (version, &release),
        (installer, signature),
        &folder,
        report,
        control,
    );
    if !matches!(ended, Ended::Verified(..)) {
        // A package no check accepted, or none at all, is not kept.
        let _ = std::fs::remove_dir_all(&folder);
    }
    ended
}

/// The signature file first, then the package, then the checks of the package.
fn fetch_and_verify(
    arch: ArchToken,
    deps: &UpdateDeps,
    (version, release): (LegacyVersion, &str),
    (installer, signature): (&Asset, &Asset),
    folder: &std::path::Path,
    report: &dyn Fn(UpdateReport),
    control: &Control,
) -> Ended {
    let refused = |reason: &dyn std::fmt::Display| {
        tracing::warn!(reason = %reason, "update verification failed");
        Ended::Failed(UpdateFailure::VerificationFailed)
    };
    // Nothing of the package is requested before the signature file accepts the release (D-11).
    let sig_bytes = match deps.client.get_bytes(&signature.url, SIGNATURE_CAP) {
        Ok(bytes) => bytes,
        Err(error) => {
            tracing::warn!(%error, "the update signature file was not downloaded");
            return Ended::Failed(UpdateFailure::DownloadFailed);
        }
    };
    let (signed, role) = match verify::check_signature(&sig_bytes, deps.keys, release, arch) {
        Ok(checked) => checked,
        Err(error) => return refused(&error),
    };
    let Some(asset) = signed.assets.iter().find(|asset| asset.name == installer.name) else {
        return refused(&"the signature does not name the installer");
    };

    let dest = folder.join(&installer.name);
    let shown = |stage: UpdateStage, done: u64, total: u64| UpdateView {
        stage,
        version: Some(version.to_string()),
        done,
        total,
        failure: None,
        manual: control.manual(),
    };
    if let Ok(part) = std::fs::metadata(folder.join(format!("{}.part", installer.name))) {
        tracing::info!(at = part.len(), "update download resumed");
    }
    tracing::info!("update download started");
    report(UpdateReport::SetState(true));
    report(UpdateReport::State(shown(UpdateStage::Downloading, 0, asset.size)));
    let result = deps.client.download_resumable(
        &installer.url,
        &dest,
        asset.size,
        &control.cancel,
        &mut |done, total| {
            report(UpdateReport::State(shown(
                UpdateStage::Downloading,
                done,
                total.unwrap_or(asset.size),
            )));
        },
        &|| control.limit(),
        STALL_AFTER,
    );
    report(UpdateReport::SetState(false));
    if let Err(error) = result {
        return match error.kind() {
            ErrorKind::Cancelled => {
                tracing::info!("update stopped");
                Ended::Failed(UpdateFailure::Stopped)
            }
            // More bytes than the signature says: a package of another size is refused like any other check.
            ErrorKind::TooLarge => refused(&error),
            _ => {
                tracing::warn!(%error, "the update package was not downloaded");
                Ended::Failed(UpdateFailure::DownloadFailed)
            }
        };
    }

    report(UpdateReport::State(shown(
        UpdateStage::Verifying,
        asset.size,
        asset.size,
    )));
    let verified = match verify::verify_package(&signed, &dest) {
        Ok(verified) => verified,
        Err(error) => return refused(&error),
    };
    // The file that will run (the installer, or the one extracted from the archive): a signature the OS trusts must be the expected
    // publisher's; none, or one the OS does not trust, leaves the Ed25519 signature as the anchor (D-11).
    if let Err(reason) = publisher_verdict(deps.publisher.publisher(&verified.installer)) {
        return refused(&reason);
    }
    tracing::info!(role = ?role, "update verified");
    Ended::Verified(version, verified.installer)
}

/// What the Authenticode read means for the update: a trusted signer must be [`EXPECTED_PUBLISHER`]; no trusted publisher, and an OS
/// without Authenticode, pass; a changed file or any other error fails.
fn publisher_verdict(answer: Result<Option<String>, TrustError>) -> Result<(), String> {
    match answer {
        Ok(None) | Err(TrustError::Unsupported) => Ok(()),
        Ok(Some(name)) if name == EXPECTED_PUBLISHER => Ok(()),
        Ok(Some(name)) => Err(format!("the file is signed by {name}, not by {EXPECTED_PUBLISHER}")),
        Err(error) => Err(error.to_string()),
    }
}

/// The Update post of one check: sent once, only when the person answered the data question and allowed statistics (D-42). A
/// refusal or a failure is logged and the check goes on; the ID is never logged.
fn post(kind: CheckKind, snapshot: &Snapshot, sink: &mut dyn UpdateSink) {
    if !snapshot.may_post {
        tracing::info!(reason = "statistics are not allowed", "update post skipped");
        return;
    }
    let payload = UpdateTelemetry {
        app_version: snapshot.running.to_string(),
        update_auto_type: kind.post_name(snapshot).to_owned(),
    };
    match sink.post_update(&snapshot.identity, &payload) {
        Ok(status) => tracing::info!(status, "update post"),
        Err(DownloadPostError::NotSent(what)) => tracing::info!(reason = what, "update post skipped"),
        Err(DownloadPostError::Http(error)) => tracing::info!(reason = %error, "update post failed"),
    }
}

/// Puts `Update.State` back to false: at the start and the exit of the service (legacy: a download that was cut short must not leave it on).
pub fn reset_state(host: &mut SettingsHost) {
    if let Err(reason) = host.set_update_state(false) {
        tracing::warn!(reason, "the update state was not reset");
    }
}

/// Applies what the thread of a check reported on the service loop, the only settings writer (D-032): the time is saved, and
/// the event for the Portal, if there is one, is returned.
pub fn handle_report(host: &mut SettingsHost, report: UpdateReport) -> Option<PortalEvent> {
    match report {
        UpdateReport::State(view) => Some(PortalEvent::UpdateState(view)),
        UpdateReport::SaveTime(time) => {
            if let Err(reason) = host.set_update_time(time) {
                tracing::warn!(reason, "the update check time was not saved");
            }
            None
        }
        UpdateReport::SetState(state) => {
            if let Err(reason) = host.set_update_state(state) {
                tracing::warn!(reason, "the update state was not saved");
            }
            None
        }
    }
}

/// The latest update state the service told the Portal, so a Portal that connects while a check runs shows where it is (05-81).
/// The service keeps it for the whole run; a Portal that connects later gets it right after its Welcome.
#[derive(Debug, Default)]
pub struct LatestState(Option<UpdateView>);

impl LatestState {
    /// Marks the state of the check that runs as one the person asked for and returns it, so a Portal shows it with its errors.
    pub fn shown(&mut self) -> Option<PortalEvent> {
        let view = self.0.as_mut()?;
        view.manual = true;
        Some(PortalEvent::UpdateState(view.clone()))
    }

    /// Whether an update package is being downloaded or checked now: the package sits in `Cache/Bundle`, so a Clear Cache waits
    /// (WR-08). The installer's own stage is left out: it runs from the file and the file is locked while it does.
    #[must_use]
    pub fn downloading(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|view| matches!(view.stage, UpdateStage::Downloading | UpdateStage::Verifying))
    }

    /// Remembers `event` when it is an update state.
    pub fn note(&mut self, event: &PortalEvent) {
        if let PortalEvent::UpdateState(view) = event {
            self.0 = Some(view.clone());
        }
    }

    /// The event a Portal gets right after its Welcome, when a state is known.
    #[must_use]
    pub fn follow_up(&self) -> Option<PortalEvent> {
        self.0.clone().map(PortalEvent::UpdateState)
    }

    /// The update events a Portal gets right after its Welcome: the latest state when one is known. For the Update window this service
    /// started for its check (`started_for_check`) a Focus on the Update page follows it, which tells the window that the service shows
    /// its check there, so it asks for none (one action, one request: 261216-mot). That window started for an automatic check that
    /// already failed gets Close instead, as the Withdraw step closes it once it is registered (no automatic check shows its error).
    /// Nothing when no state is known, so a window then asks as one started by hand.
    #[must_use]
    pub fn after_welcome(&self, started_for_check: bool) -> Vec<PortalEvent> {
        let (Some(state), Some(view)) = (self.follow_up(), &self.0) else {
            return Vec::new();
        };
        if !started_for_check {
            return vec![state];
        }
        if view.stage == UpdateStage::Failed && !view.manual {
            return vec![PortalEvent::Close];
        }
        vec![
            state,
            PortalEvent::Focus {
                page: Some(PortalPage::Update),
            },
        ]
    }
}

/// The check time as the settings keep it: the local time of the OS (legacy `DateTime.Now` text), or `None` when it cannot be shown.
fn check_time() -> Option<String> {
    local_date_time(SystemTime::now())
}

#[cfg(test)]
#[path = "../../../crates/sucrose-http/tests/support/fake_server.rs"]
mod fake_server;

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::Path,
        sync::{Mutex, mpsc},
        time::{Duration, Instant},
    };

    use sha2::{Digest, Sha256};
    use sucrose_update::{
        keys::{KeyRole, TEST_KEYS, test_seed},
        naming::{installer_name, parse_tag, release_text, signature_name},
        signature::{SignedAsset, sign},
    };

    use super::{
        fake_server::{FakeServer, Recorded, Route},
        *,
    };
    use crate::crash::test_support::Scratch;

    const WAIT: Duration = Duration::from_secs(10);

    /// The release the download tests serve.
    const TAG: &str = "v26.12.2.1";
    const RELEASE: &str = "26.12.2.1";

    type Log = Arc<Mutex<Vec<String>>>;

    struct FakeSink {
        log: Log,
        answer: Result<u16, DownloadPostError>,
    }

    impl UpdateSink for FakeSink {
        fn post_update(&mut self, _identity: &str, payload: &UpdateTelemetry) -> Result<u16, DownloadPostError> {
            self.log
                .lock()
                .expect("log")
                .push(format!("post:{}:{}", payload.update_auto_type, payload.app_version));
            self.answer.clone()
        }
    }

    struct FakeSource {
        log: Log,
        answer: Result<Vec<u8>, HttpError>,
        /// When set, the read waits until the test sends on it.
        gate: Option<mpsc::Receiver<()>>,
    }

    impl ReleaseSource for FakeSource {
        fn fetch(&mut self) -> Result<Vec<u8>, HttpError> {
            self.log.lock().expect("log").push("fetch".to_owned());
            if let Some(gate) = &self.gate {
                let _ = gate.recv_timeout(WAIT);
            }
            self.answer.clone()
        }
    }

    /// A fake Authenticode read.
    struct FakePublisher(Result<Option<String>, TrustError>);

    impl PublisherCheck for FakePublisher {
        fn publisher(&self, _path: &Path) -> Result<Option<String>, TrustError> {
            self.0.clone()
        }
    }

    /// The deps of a check whose downloads go to `client`, into `<scratch>/Bundle`, verified with `keys`.
    fn deps_with(
        scratch: &Scratch,
        log: &Log,
        list: Result<Vec<u8>, HttpError>,
        gate: Option<mpsc::Receiver<()>>,
        client: Client,
        keys: &'static [TrustedKey],
    ) -> UpdateDeps {
        UpdateDeps {
            sink: Box::new(FakeSink {
                log: Arc::clone(log),
                answer: Ok(200),
            }),
            source: Box::new(FakeSource {
                log: Arc::clone(log),
                answer: list,
                gate,
            }),
            client,
            bundle_root: Some(scratch.0.join("Bundle")),
            keys,
            publisher: Box::new(FakePublisher(Ok(None))),
            runner: Box::new(RecordingRunner::default()),
        }
    }

    /// The deps of a check that reads no package: its client reaches nothing but a closed local port.
    fn deps(
        scratch: &Scratch,
        log: &Log,
        list: Result<Vec<u8>, HttpError>,
        gate: Option<mpsc::Receiver<()>>,
    ) -> UpdateDeps {
        deps_with(scratch, log, list, gate, Client::for_test("http://127.0.0.1:9"), &[])
    }

    fn running() -> LegacyVersion {
        LegacyVersion::parse("26.12.1.1").expect("version")
    }

    fn snapshot(may_post: bool) -> Snapshot {
        Snapshot {
            identity: "3d3b197b-1833-6444-106f-41ddf733783b".to_owned(),
            may_post,
            channel: Channel::Release,
            extension: Extension::Executable,
            arch: Some(ArchToken::X64),
            running: running(),
            limit: None,
            auto_type: UpdateAutoType::SemiSilent,
        }
    }

    /// A release list whose newest stable release is `tag`; `with_assets` says whether it holds the files of x64.
    fn list(tag: &str, with_assets: bool) -> Vec<u8> {
        let assets = with_assets.then_some((
            "https://example.invalid/installer",
            "https://example.invalid/signature",
            10,
        ));
        list_at(tag, assets)
    }

    /// A release list whose newest stable release is `tag`, with the installer and the signature file at these addresses.
    fn list_at(tag: &str, files: Option<(&str, &str, usize)>) -> Vec<u8> {
        let text = release_text(parse_tag(tag).expect("tag")).expect("text");
        let assets = match files {
            Some((installer, signature, size)) => vec![
                serde_json::json!({
                    "name": installer_name(ArchToken::X64, &text, Extension::Executable),
                    "size": size,
                    "browser_download_url": installer,
                }),
                serde_json::json!({
                    "name": signature_name(ArchToken::X64, &text),
                    "size": 10,
                    "browser_download_url": signature,
                }),
            ],
            None => Vec::new(),
        };
        serde_json::to_vec(&serde_json::json!([{
            "tag_name": tag,
            "prerelease": false,
            "assets": assets,
        }]))
        .expect("json")
    }

    fn collector() -> (Report, mpsc::Receiver<UpdateReport>) {
        let (sender, receiver) = mpsc::channel();
        let sender = Mutex::new(sender);
        let report: Report = Arc::new(move |item| {
            let _ = sender.lock().expect("sender").send(item);
        });
        (report, receiver)
    }

    /// How long no report may arrive after the Installing state before [`collect_all`] takes the check to be waiting for its installer.
    const INSTALLING_QUIET: Duration = Duration::from_millis(1_000);

    /// Every report of the check, until its thread has ended (the thread owns the only sender, so the channel closes then). A check
    /// that reached the Installing state stays alive while its fake installer process runs (05-103): such a check is over for the test
    /// when nothing follows the Installing state for [`INSTALLING_QUIET`].
    fn collect_all(receiver: &mpsc::Receiver<UpdateReport>) -> Vec<UpdateReport> {
        let mut seen = Vec::new();
        loop {
            let installing = matches!(
                seen.iter().rev().find_map(|item| match item {
                    UpdateReport::State(view) => Some(view.stage),
                    UpdateReport::SaveTime(_) | UpdateReport::SetState(_) => None,
                }),
                Some(UpdateStage::Installing)
            );
            match receiver.recv_timeout(if installing { INSTALLING_QUIET } else { WAIT }) {
                Ok(item) => seen.push(item),
                Err(mpsc::RecvTimeoutError::Disconnected) => return seen,
                Err(mpsc::RecvTimeoutError::Timeout) if installing => return seen,
                Err(mpsc::RecvTimeoutError::Timeout) => panic!("the check ends in time, it reported {seen:?}"),
            }
        }
    }

    fn states(reports: &[UpdateReport]) -> Vec<(UpdateStage, Option<UpdateFailure>, Option<String>)> {
        reports
            .iter()
            .filter_map(|item| match item {
                UpdateReport::State(view) => Some((view.stage, view.failure, view.version.clone())),
                UpdateReport::SaveTime(_) | UpdateReport::SetState(_) => None,
            })
            .collect()
    }

    /// The stages the check went through, one entry for each run of the same stage.
    fn stages(reports: &[UpdateReport]) -> Vec<UpdateStage> {
        let mut stages: Vec<UpdateStage> = states(reports).into_iter().map(|state| state.0).collect();
        stages.dedup();
        stages
    }

    fn run(snapshot: Snapshot, list: Result<Vec<u8>, HttpError>) -> (Vec<UpdateReport>, Vec<String>) {
        let scratch = Scratch::new("update-run");
        let log: Log = Arc::default();
        let (report, receiver) = collector();
        let mut module = UpdateModule::new();
        assert!(module.start(CheckKind::Manual, snapshot, deps(&scratch, &log, list, None), report));
        let seen = collect_all(&receiver);
        let calls = log.lock().expect("log").clone();
        (seen, calls)
    }

    fn test_keys() -> &'static [TrustedKey] {
        &*TEST_KEYS
    }

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn package(len: usize) -> Vec<u8> {
        (0..len)
            .map(|index| u8::try_from(index % 251).expect("a number below 251 is a byte"))
            .collect()
    }

    fn installer() -> String {
        installer_name(ArchToken::X64, RELEASE, Extension::Executable)
    }

    /// The `.sig` file of `release` for x64 that signs `bytes` as the installer, with the active test key.
    fn signature_file(release: &str, bytes: &[u8]) -> String {
        let asset = SignedAsset {
            name: installer(),
            size: bytes.len() as u64,
            sha256: hex(bytes),
        };
        sign(
            &test_seed(KeyRole::Active),
            release,
            sucrose_update::signature::Arch::X64,
            vec![asset],
        )
        .to_json()
    }

    /// A server with `/sig` (the `.sig` file of `sig_release` over `signed`) and `/package` (what `route` answers).
    fn serve(
        sig_release: &str,
        signed: &[u8],
        route: impl Fn(&Recorded) -> Route + Send + Sync + 'static,
    ) -> FakeServer {
        let sig = signature_file(sig_release, signed);
        FakeServer::start_handler(move |request| match request.path.as_str() {
            "/sig" => Route::ok(sig.clone()),
            "/package" => route(request),
            _ => Route::status(404),
        })
    }

    /// The list of the release with its files on `server`; `size` is what the list says the installer has.
    fn list_for(server: &FakeServer, size: usize) -> Vec<u8> {
        list_at(TAG, Some((&server.at("/package"), &server.at("/sig"), size)))
    }

    /// A check against `server` with the given key set; the files it leaves are under `<scratch>/Bundle`.
    fn run_against(
        scratch: &Scratch,
        server: &FakeServer,
        size: usize,
        keys: &'static [TrustedKey],
    ) -> Vec<UpdateReport> {
        let log: Log = Arc::default();
        let (report, receiver) = collector();
        let mut module = UpdateModule::new();
        let deps = deps_with(
            scratch,
            &log,
            Ok(list_for(server, size)),
            None,
            Client::for_test(&server.url()),
            keys,
        );
        assert!(module.start(CheckKind::Manual, snapshot(false), deps, report));
        collect_all(&receiver)
    }

    /// Every file under `folder`, however deep.
    fn files_under(folder: &Path) -> Vec<std::path::PathBuf> {
        let mut files = Vec::new();
        let Ok(entries) = fs::read_dir(folder) else {
            return files;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                files.extend(files_under(&path));
            } else {
                files.push(path);
            }
        }
        files
    }

    #[test]
    fn a_manual_check_posts_visible_then_reports_up_to_date() {
        let (seen, calls) = run(snapshot(true), Ok(list("v26.12.1.1", true)));

        assert_eq!(calls, vec!["post:Visible:26.12.1.1", "fetch"], "the post comes first");
        assert_eq!(
            states(&seen),
            vec![
                (UpdateStage::Checking, None, None),
                (UpdateStage::UpToDate, None, Some("26.12.1.1".to_owned())),
            ]
        );
        assert!(
            seen.iter()
                .all(|item| !matches!(item, UpdateReport::State(view) if !view.manual)),
            "a check of the person's own is manual"
        );
    }

    #[test]
    fn no_post_is_sent_before_the_answer_or_with_statistics_off() {
        let mut settings = Settings::default();
        for (answered, statistics) in [(false, true), (true, false), (false, false)] {
            settings.general.consent_answered = answered;
            settings.general.telemetry_data = statistics;
            assert!(
                !Snapshot::of(&settings).may_post,
                "answered={answered} statistics={statistics}"
            );
        }
        settings.general.consent_answered = true;
        settings.general.telemetry_data = true;
        assert!(Snapshot::of(&settings).may_post);

        let (seen, calls) = run(snapshot(false), Ok(list("v26.12.1.1", true)));

        assert_eq!(calls, vec!["fetch"], "the release list is read, nothing is posted");
        assert_eq!(states(&seen).last().expect("final").0, UpdateStage::UpToDate);
    }

    #[test]
    fn a_newer_release_for_this_architecture_is_found() {
        // The addresses of this list lead nowhere a test client may go, so the download after the find fails; the find itself is
        // reported first.
        let (seen, _) = run(snapshot(true), Ok(list("v26.12.2.1", true)));

        assert!(
            states(&seen).contains(&(UpdateStage::Found, None, Some("26.12.2.1".to_owned()))),
            "{seen:?}"
        );
    }

    #[test]
    fn a_release_without_a_package_for_this_computer_fails_with_no_installer() {
        let (seen, _) = run(snapshot(true), Ok(list("v26.12.2.1", false)));

        assert_eq!(
            states(&seen).last().expect("final"),
            &(UpdateStage::Failed, Some(UpdateFailure::NoInstallerForArch), None)
        );
    }

    #[test]
    fn a_release_list_that_cannot_be_read_fails_with_releases_unreadable() {
        let (seen, calls) = run(snapshot(true), Ok(b"this is not json".to_vec()));

        assert_eq!(
            states(&seen).last().expect("final"),
            &(UpdateStage::Failed, Some(UpdateFailure::ReleasesUnreadable), None)
        );
        assert_eq!(calls.len(), 2, "the post came before the read");
    }

    #[test]
    fn no_connection_fails_with_no_connection() {
        let (seen, _) = run(snapshot(true), Err(HttpError::Unreachable("down".to_owned())));

        assert_eq!(
            states(&seen).last().expect("final"),
            &(UpdateStage::Failed, Some(UpdateFailure::NoConnection), None)
        );
    }

    #[test]
    fn a_check_that_fails_before_the_post_sends_none() {
        let mut snap = snapshot(true);
        snap.arch = None;

        let (seen, calls) = run(snap, Ok(list("v26.12.2.1", true)));

        assert!(calls.is_empty(), "no post and no read: {calls:?}");
        assert_eq!(
            states(&seen).last().expect("final"),
            &(UpdateStage::Failed, Some(UpdateFailure::NoInstallerForArch), None)
        );
    }

    #[test]
    fn a_second_check_while_one_runs_starts_nothing() {
        let scratch = Scratch::new("update-second");
        let log: Log = Arc::default();
        let (report, receiver) = collector();
        let (release, gate) = mpsc::channel();
        let mut module = UpdateModule::new();
        assert!(module.start(
            CheckKind::Manual,
            snapshot(true),
            deps(&scratch, &log, Ok(list("v26.12.1.1", true)), Some(gate)),
            Arc::clone(&report)
        ));
        // The first check is inside its read: it has posted and is waiting.
        let deadline = Instant::now() + WAIT;
        while !log.lock().expect("log").contains(&"fetch".to_owned()) {
            assert!(Instant::now() < deadline, "the check reaches its read");
            thread::sleep(Duration::from_millis(5));
        }

        let (second_log, second_deps) = {
            let second_log: Log = Arc::default();
            (
                Arc::clone(&second_log),
                deps(&scratch, &second_log, Ok(Vec::new()), None),
            )
        };
        assert!(!module.start(CheckKind::Manual, snapshot(true), second_deps, report));

        assert!(
            second_log.lock().expect("log").is_empty(),
            "the second check did nothing"
        );
        release.send(()).expect("release");
        let seen = collect_all(&receiver);
        assert_eq!(states(&seen).last().expect("final").0, UpdateStage::UpToDate);
        assert_eq!(
            log.lock()
                .expect("log")
                .iter()
                .filter(|call| call.starts_with("post:"))
                .count(),
            1,
            "one post for the one check"
        );
    }

    #[test]
    fn two_checks_send_two_posts_one_each() {
        let scratch = Scratch::new("update-two");
        let log: Log = Arc::default();
        let mut module = UpdateModule::new();
        for _ in 0..2 {
            let (report, receiver) = collector();
            assert!(module.start(
                CheckKind::Manual,
                snapshot(true),
                deps(&scratch, &log, Ok(list("v26.12.1.1", true)), None),
                report
            ));
            collect_all(&receiver);
        }

        let posts = log
            .lock()
            .expect("log")
            .iter()
            .filter(|call| call.starts_with("post:"))
            .count();
        assert_eq!(posts, 2);
    }

    #[test]
    fn the_check_time_is_saved_through_the_loop() {
        let (seen, _) = run(snapshot(true), Ok(list("v26.12.1.1", true)));
        let times: Vec<String> = seen
            .iter()
            .filter_map(|item| match item {
                UpdateReport::SaveTime(time) => Some(time.clone()),
                UpdateReport::State(_) | UpdateReport::SetState(_) => None,
            })
            .collect();
        assert_eq!(times.len(), 1, "one time for one check");
        assert!(!times[0].is_empty());

        // The loop side: no settings file is read or written, so the save is refused and says so without a panic; the pure
        // step that the real host runs stores exactly the reported text.
        let mut host = SettingsHost::unsaved(Settings::default());
        for item in seen.clone() {
            if let Some(event) = handle_report(&mut host, item) {
                assert!(matches!(event, PortalEvent::UpdateState(_)));
            }
        }
        let scratch = Scratch::new("update-time-saved");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        let before = host.settings().update.time.clone();
        for item in seen {
            handle_report(&mut host, item);
        }
        assert_eq!(host.settings().update.time, times[0]);
        assert_ne!(host.settings().update.time, before);
    }

    #[test]
    fn a_found_release_downloads_and_verifies_against_the_fake_server() {
        let scratch = Scratch::new("update-download");
        let bytes = package(300_000);
        let served = bytes.clone();
        let server = serve(RELEASE, &bytes, move |request| Route::ranged(&served, request));

        let seen = run_against(&scratch, &server, bytes.len(), test_keys());

        assert_eq!(
            stages(&seen),
            vec![
                UpdateStage::Checking,
                UpdateStage::Found,
                UpdateStage::Downloading,
                UpdateStage::Verifying,
                UpdateStage::Installing
            ],
            "{seen:?}"
        );
        // Update.State is true while the package downloads and false after.
        let marks: Vec<String> = seen
            .iter()
            .filter_map(|item| match item {
                UpdateReport::SetState(state) => Some(format!("state:{state}")),
                UpdateReport::State(view) if view.stage == UpdateStage::Downloading => Some("downloading".to_owned()),
                _ => None,
            })
            .collect();
        assert_eq!(marks.first().map(String::as_str), Some("state:true"), "{marks:?}");
        assert_eq!(marks.last().map(String::as_str), Some("state:false"), "{marks:?}");
        assert!(
            marks[1..marks.len() - 1].iter().all(|mark| mark == "downloading"),
            "{marks:?}"
        );
        let last_download = seen
            .iter()
            .filter_map(|item| match item {
                UpdateReport::State(view) if view.stage == UpdateStage::Downloading => Some((view.done, view.total)),
                _ => None,
            })
            .next_back()
            .expect("a download state");
        assert_eq!(last_download, (300_000, 300_000));
        let state_scratch = Scratch::new("update-state-saved");
        let (mut host, _) = SettingsHost::open(&state_scratch.0, None);
        handle_report(&mut host, UpdateReport::SetState(true));
        assert!(host.settings().update.state);
        handle_report(&mut host, UpdateReport::SetState(false));
        assert!(!host.settings().update.state);

        let files = files_under(&scratch.0.join("Bundle"));
        assert_eq!(files.len(), 1, "{files:?}");
        assert_eq!(
            files[0].file_name().and_then(|name| name.to_str()),
            Some(installer().as_str())
        );
        assert_eq!(fs::read(&files[0]).expect("the package"), bytes);
        let paths: Vec<String> = server.requests().into_iter().map(|request| request.path).collect();
        assert_eq!(paths, vec!["/sig", "/package"], "the signature is read first");
    }

    #[test]
    fn a_tampered_package_is_deleted_and_reported() {
        let scratch = Scratch::new("update-tampered");
        let signed = package(50_000);
        let mut served = signed.clone();
        served[20_000] ^= 1;
        let server = serve(RELEASE, &signed, move |request| Route::ranged(&served, request));

        let seen = run_against(&scratch, &server, signed.len(), test_keys());

        assert_eq!(
            states(&seen).last().expect("final"),
            &(UpdateStage::Failed, Some(UpdateFailure::VerificationFailed), None)
        );
        assert!(
            stages(&seen).contains(&UpdateStage::Verifying),
            "the package was downloaded and looked at"
        );
        assert!(
            files_under(&scratch.0.join("Bundle")).is_empty(),
            "a refused package is deleted"
        );
        assert_eq!(
            seen.iter().rev().find_map(|item| match item {
                UpdateReport::SetState(state) => Some(*state),
                _ => None,
            }),
            Some(false),
            "Update.State is false again"
        );
    }

    #[test]
    fn stop_ends_the_download_and_reports_stopped() {
        let scratch = Scratch::new("update-stop");
        let signed = package(1_000);
        let server = serve(RELEASE, &signed, |_| {
            Route::stalling(vec![1_u8; 10], 1_000, Duration::from_secs(3))
        });
        let log: Log = Arc::default();
        let (report, receiver) = collector();
        let mut module = UpdateModule::new();
        let deps = deps_with(
            &scratch,
            &log,
            Ok(list_for(&server, 1_000)),
            None,
            Client::for_test(&server.url()),
            test_keys(),
        );
        let started = Instant::now();
        assert!(module.start(CheckKind::Manual, snapshot(false), deps, report));
        let deadline = Instant::now() + WAIT;
        while !server.requests().iter().any(|request| request.path == "/package") {
            assert!(Instant::now() < deadline, "the download reaches the package");
            thread::sleep(Duration::from_millis(10));
        }

        module.stop();
        let seen = collect_all(&receiver);

        assert_eq!(
            states(&seen).last().expect("final"),
            &(UpdateStage::Failed, Some(UpdateFailure::Stopped), None)
        );
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "the stop is not held up by the server"
        );
        assert!(files_under(&scratch.0.join("Bundle")).is_empty());
        module.stop();
    }

    #[test]
    fn the_limit_is_limit_value_times_limit_type_and_0_is_none() {
        assert_eq!(limit_bytes(800, "Kilobyte"), Some(819_200));
        assert_eq!(limit_bytes(10, "Megabyte"), Some(10_485_760));
        assert_eq!(
            limit_bytes(9, "Bit"),
            Some(1),
            "9 bits are 1.125 bytes, the integer part is 1"
        );
        assert_eq!(limit_bytes(7, "Bit"), None, "less than one byte is no limit");
        assert_eq!(limit_bytes(0, "Kilobyte"), None);
        assert_eq!(
            limit_bytes(99_999_999, "Yottabyte"),
            None,
            "a value that does not fit an i64 is no limit"
        );
        assert_eq!(limit_bytes(3, "Byte"), Some(3));
        let mut settings = Settings::default();
        settings.update.limit_value = 800;
        settings.update.limit_type = "Kilobyte".to_owned();
        assert_eq!(Snapshot::of(&settings).limit, Some(819_200));
    }

    #[test]
    fn the_bundle_folder_is_cleared_when_a_check_starts() {
        let scratch = Scratch::new("update-clear");
        let bundle = scratch.0.join("Bundle");
        fs::create_dir_all(bundle.join("old")).expect("an old folder");
        fs::write(bundle.join("old").join("leftover.bin"), b"x").expect("an old file");
        fs::write(bundle.join("stale.txt"), b"x").expect("a stale file");
        let log: Log = Arc::default();
        let (report, receiver) = collector();
        let mut module = UpdateModule::new();
        // The list names addresses the test client may not reach, so the check ends after it cleared the folder.
        let deps = deps(&scratch, &log, Ok(list("v26.12.2.1", true)), None);
        assert!(module.start(CheckKind::Manual, snapshot(false), deps, report));

        let seen = collect_all(&receiver);

        assert_eq!(
            states(&seen).last().expect("final"),
            &(UpdateStage::Failed, Some(UpdateFailure::DownloadFailed), None)
        );
        assert!(!bundle.join("old").exists());
        assert!(!bundle.join("stale.txt").exists());
    }

    #[test]
    fn the_signature_is_checked_before_the_package_download() {
        let scratch = Scratch::new("update-sig-first");
        let bytes = package(10_000);
        let served = bytes.clone();
        // A signature of another release, and a set that holds no key (a product build before 05-98).
        let server = serve("26.12.9.9", &bytes, move |request| Route::ranged(&served, request));

        let seen = run_against(&scratch, &server, bytes.len(), &[]);

        assert_eq!(
            states(&seen).last().expect("final"),
            &(UpdateStage::Failed, Some(UpdateFailure::VerificationFailed), None)
        );
        let paths: Vec<String> = server.requests().into_iter().map(|request| request.path).collect();
        assert_eq!(paths, vec!["/sig"], "no request for the package");
        assert!(files_under(&scratch.0.join("Bundle")).is_empty());
    }

    #[test]
    fn a_trusted_signature_of_another_publisher_is_refused() {
        let bytes = package(20_000);
        // (what the OS says, whether the update is kept)
        let cases: [(Result<Option<String>, TrustError>, bool); 6] = [
            (Ok(Some("Microsoft Corporation".to_owned())), false),
            (Ok(Some("SignPath Foundation ".to_owned())), false),
            (Ok(None), true),
            (Ok(Some(EXPECTED_PUBLISHER.to_owned())), true),
            (Err(TrustError::Unsupported), true),
            (Err(TrustError::BadSignature), false),
        ];
        for (answer, kept) in cases {
            let scratch = Scratch::new("update-publisher");
            let served = bytes.clone();
            let server = serve(RELEASE, &bytes, move |request| Route::ranged(&served, request));
            let log: Log = Arc::default();
            let (report, receiver) = collector();
            let mut module = UpdateModule::new();
            let mut deps = deps_with(
                &scratch,
                &log,
                Ok(list_for(&server, bytes.len())),
                None,
                Client::for_test(&server.url()),
                test_keys(),
            );
            deps.publisher = Box::new(FakePublisher(answer.clone()));
            assert!(module.start(CheckKind::Manual, snapshot(false), deps, report));

            let seen = collect_all(&receiver);

            let last = states(&seen).last().expect("final").clone();
            let files = files_under(&scratch.0.join("Bundle"));
            if kept {
                assert_eq!(last.0, UpdateStage::Installing, "{answer:?}");
                assert_eq!(files.len(), 1, "{answer:?}");
            } else {
                assert_eq!(
                    last,
                    (UpdateStage::Failed, Some(UpdateFailure::VerificationFailed), None),
                    "{answer:?}"
                );
                assert!(files.is_empty(), "a refused package is deleted: {answer:?}");
            }
        }
    }

    #[test]
    fn a_portal_that_connects_during_a_check_gets_the_running_state() {
        use sucrose_ipc::portal::PORTAL_PROTOCOL_VERSION;

        use crate::portal_link::{PortalAdmission, PortalLink, PortalRegistry};

        fn state(stage: UpdateStage, done: u64) -> PortalEvent {
            PortalEvent::UpdateState(UpdateView {
                stage,
                version: Some("26.12.3.1".to_owned()),
                done,
                total: 10,
                failure: None,
                manual: true,
            })
        }
        /// A Portal's connection: what the service wrote to it, in order. The Welcome is stood for by a Focus.
        fn connect(latest: &LatestState, id: u64) -> Vec<PortalEvent> {
            let written = Arc::new(Mutex::new(Vec::new()));
            let record = Arc::clone(&written);
            let link = PortalLink::start("test-portal-writer".to_owned(), id, 100, move |event| {
                record.lock().expect("record").push(event);
                true
            })
            .expect("the writer thread starts");
            let mut registry = PortalRegistry::default();
            let welcome = || PortalEvent::Focus { page: None };
            assert_eq!(
                registry.admit(link, PORTAL_PROTOCOL_VERSION, false, welcome),
                PortalAdmission::Register
            );
            // What the service does once a Portal registered.
            let after = latest.after_welcome(false);
            let expected = 1 + after.len();
            for event in after {
                registry.send(event);
            }
            let deadline = Instant::now() + WAIT;
            loop {
                let events = written.lock().expect("record").clone();
                if events.len() >= expected || Instant::now() > deadline {
                    return events;
                }
                thread::sleep(Duration::from_millis(5));
            }
        }

        let mut latest = LatestState::default();
        assert_eq!(
            connect(&latest, 1),
            [PortalEvent::Focus { page: None }],
            "nothing is known before a check"
        );

        // The check runs: the states the loop sends, and an event that is no update state.
        latest.note(&state(UpdateStage::Checking, 0));
        latest.note(&state(UpdateStage::Downloading, 3));
        latest.note(&PortalEvent::Close);
        assert_eq!(
            connect(&latest, 2),
            [PortalEvent::Focus { page: None }, state(UpdateStage::Downloading, 3)],
            "the Portal gets the running state right after its Welcome"
        );

        // The latest state replaces the earlier one, an end state included.
        latest.note(&state(UpdateStage::Downloading, 9));
        latest.note(&PortalEvent::UpdateState(UpdateView {
            stage: UpdateStage::Failed,
            version: None,
            done: 0,
            total: 0,
            failure: Some(UpdateFailure::Stopped),
            manual: true,
        }));
        let after = connect(&latest, 3);
        assert_eq!(after.len(), 2);
        assert!(matches!(&after[1], PortalEvent::UpdateState(view) if view.stage == UpdateStage::Failed));
    }

    /// Records what the module asks the runner to start; `fail` makes the start fail. The fake process it hands back runs until the
    /// test calls [`RecordingRunner::release`] (or, for a test that never does, until [`FAKE_PROCESS_LIFETIME`] has passed, so no
    /// thread polls for ever).
    type Run = (PathBuf, Vec<String>, PathBuf);

    /// How long a fake installer process runs when the test never releases it; longer than [`WAIT`].
    const FAKE_PROCESS_LIFETIME: Duration = Duration::from_secs(20);

    #[derive(Clone, Default)]
    struct RecordingRunner {
        runs: Arc<Mutex<Vec<Run>>>,
        fail: bool,
        /// `Some(code)` once the test released the fake process with that exit code.
        exit: Arc<Mutex<Option<i32>>>,
    }

    impl RecordingRunner {
        /// Ends the fake installer process with `code`.
        fn release(&self, code: i32) {
            *self.exit.lock().expect("exit") = Some(code);
        }

        /// A guard that releases the fake process when the test ends, also by a failed assertion.
        fn release_on_drop(&self) -> ReleaseOnDrop {
            ReleaseOnDrop(self.clone())
        }
    }

    struct ReleaseOnDrop(RecordingRunner);

    impl Drop for ReleaseOnDrop {
        fn drop(&mut self) {
            self.0.release(0);
        }
    }

    struct FakeProcess {
        exit: Arc<Mutex<Option<i32>>>,
        expires: Instant,
    }

    impl InstallerProcess for FakeProcess {
        fn try_wait(&mut self) -> std::io::Result<Option<Option<i32>>> {
            if let Some(code) = *self.exit.lock().expect("exit") {
                Ok(Some(Some(code)))
            } else if Instant::now() >= self.expires {
                Ok(Some(None))
            } else {
                Ok(None)
            }
        }
    }

    impl InstallerRunner for RecordingRunner {
        fn start(&self, installer: &Path, args: &[&str], folder: &Path) -> std::io::Result<Box<dyn InstallerProcess>> {
            self.runs.lock().expect("runs").push((
                installer.to_path_buf(),
                args.iter().map(|arg| (*arg).to_owned()).collect(),
                folder.to_path_buf(),
            ));
            if self.fail {
                Err(std::io::Error::other("the installer cannot start"))
            } else {
                Ok(Box::new(FakeProcess {
                    exit: Arc::clone(&self.exit),
                    expires: Instant::now() + FAKE_PROCESS_LIFETIME,
                }))
            }
        }
    }

    /// A check of `kind` against `server` whose runner is `runner`; the reports it made.
    fn run_with(
        scratch: &Scratch,
        server: &FakeServer,
        sizes: (usize, &'static [TrustedKey]),
        check: (CheckKind, Snapshot),
        runner: &RecordingRunner,
    ) -> Vec<UpdateReport> {
        let (_module, receiver) = start_with(scratch, server, sizes, check, runner);
        collect_all(&receiver)
    }

    /// Starts a check like [`run_with`] and returns the module and the receiver of its reports without waiting for the thread to end.
    fn start_with(
        scratch: &Scratch,
        server: &FakeServer,
        (size, keys): (usize, &'static [TrustedKey]),
        (kind, snap): (CheckKind, Snapshot),
        runner: &RecordingRunner,
    ) -> (UpdateModule, mpsc::Receiver<UpdateReport>) {
        let log: Log = Arc::default();
        let (report, receiver) = collector();
        let mut module = UpdateModule::new();
        let mut deps = deps_with(
            scratch,
            &log,
            Ok(list_for(server, size)),
            None,
            Client::for_test(&server.url()),
            keys,
        );
        deps.runner = Box::new(runner.clone());
        assert!(module.start(kind, snap, deps, report));
        (module, receiver)
    }

    fn view_of(stage: UpdateStage, manual: bool) -> UpdateView {
        UpdateView {
            stage,
            version: None,
            done: 0,
            total: 0,
            failure: (stage == UpdateStage::Failed).then_some(UpdateFailure::NoConnection),
            manual,
        }
    }

    #[test]
    fn the_installer_gets_update_or_update_and_s_by_mode() {
        assert_eq!(installer_args(UpdateAutoType::Visible), ["--update"]);
        assert_eq!(installer_args(UpdateAutoType::SemiSilent), ["--update"]);
        assert_eq!(installer_args(UpdateAutoType::UpdateSilent), ["--update"]);
        assert_eq!(installer_args(UpdateAutoType::CompleteSilent), ["--update", "-s"]);
    }

    #[test]
    fn shows_window_follows_the_mode_and_a_manual_check_always_shows() {
        use Outcome::{Failed, Found, Started, UpToDate};
        let all = [Started, Found, UpToDate, Failed];
        // (mode, what an automatic check shows at Started, Found, UpToDate, Failed)
        let table = [
            (UpdateAutoType::Visible, [true, true, true, false]),
            (UpdateAutoType::SemiSilent, [false, true, false, false]),
            (UpdateAutoType::UpdateSilent, [false; 4]),
            (UpdateAutoType::CompleteSilent, [false; 4]),
        ];
        for (mode, expected) in table {
            for (outcome, shown) in all.into_iter().zip(expected) {
                assert_eq!(
                    shows_window(CheckKind::Automatic, mode, outcome),
                    shown,
                    "automatic {mode:?} {outcome:?}"
                );
                assert!(
                    shows_window(CheckKind::Manual, mode, outcome),
                    "manual {mode:?} {outcome:?} always shows, errors included"
                );
            }
        }
    }

    #[test]
    fn the_window_gate_raises_once_per_check_and_withdraws_after_an_automatic_failure() {
        use UpdateStage::{Checking, Downloading, Failed, Found, UpToDate};
        let mut gate = WindowGate::default();
        let visible = UpdateAutoType::Visible;
        assert_eq!(gate.on_state(&view_of(Checking, false), visible), WindowStep::Raise);
        assert_eq!(gate.on_state(&view_of(Found, false), visible), WindowStep::None);
        assert_eq!(gate.on_state(&view_of(Failed, false), visible), WindowStep::Withdraw);

        let mut gate = WindowGate::default();
        let semi = UpdateAutoType::SemiSilent;
        assert_eq!(gate.on_state(&view_of(Checking, false), semi), WindowStep::None);
        assert_eq!(gate.on_state(&view_of(Found, false), semi), WindowStep::Raise);
        assert_eq!(gate.on_state(&view_of(Downloading, false), semi), WindowStep::None);
        // The next check starts again from nothing.
        assert_eq!(gate.on_state(&view_of(Checking, false), semi), WindowStep::None);
        assert_eq!(gate.on_state(&view_of(UpToDate, false), semi), WindowStep::None);

        let mut gate = WindowGate::default();
        for stage in [Checking, Found, Downloading, UpToDate, Failed] {
            assert_eq!(
                gate.on_state(&view_of(stage, false), UpdateAutoType::UpdateSilent),
                WindowStep::None,
                "an invisible mode shows nothing: {stage:?}"
            );
        }

        // A check the person asked for shows from the start and keeps its error.
        let mut gate = WindowGate::default();
        assert_eq!(
            gate.on_state(&view_of(Checking, true), UpdateAutoType::CompleteSilent),
            WindowStep::Raise
        );
        assert_eq!(
            gate.on_state(&view_of(Failed, true), UpdateAutoType::CompleteSilent),
            WindowStep::None
        );
        // A manual failure with no window up yet raises one to show the error.
        let mut gate = WindowGate::default();
        assert_eq!(
            gate.on_state(&view_of(Failed, true), UpdateAutoType::UpdateSilent),
            WindowStep::Raise
        );
    }

    #[test]
    fn a_check_the_portal_asked_for_raises_no_second_window() {
        let mut gate = WindowGate::default();
        gate.asked();
        assert_eq!(
            gate.on_state(&view_of(UpdateStage::Checking, true), UpdateAutoType::SemiSilent),
            WindowStep::None
        );
        assert_eq!(
            gate.on_state(&view_of(UpdateStage::Failed, true), UpdateAutoType::SemiSilent),
            WindowStep::None,
            "its own dialog shows the error"
        );
        // The next check is the service's own again.
        assert_eq!(
            gate.on_state(&view_of(UpdateStage::Checking, true), UpdateAutoType::SemiSilent),
            WindowStep::Raise
        );

        // A request during a check that runs: the window is the Portal's from then on.
        let mut gate = WindowGate::default();
        let visible = UpdateAutoType::UpdateSilent;
        assert_eq!(
            gate.on_state(&view_of(UpdateStage::Checking, false), visible),
            WindowStep::None
        );
        gate.asked();
        assert_eq!(
            gate.on_state(&view_of(UpdateStage::Failed, true), visible),
            WindowStep::None
        );
    }

    #[test]
    fn the_update_window_the_service_started_is_told_it_shows_the_check() {
        let focus = PortalEvent::Focus {
            page: Some(PortalPage::Update),
        };
        let latest_of = |stage, manual| {
            let mut latest = LatestState::default();
            latest.note(&PortalEvent::UpdateState(view_of(stage, manual)));
            latest
        };
        let state = |stage, manual| PortalEvent::UpdateState(view_of(stage, manual));

        // No state is known: no event, so the window asks as one started by hand.
        assert_eq!(LatestState::default().after_welcome(true), []);
        assert_eq!(LatestState::default().after_welcome(false), []);

        // Another Portal gets the state alone.
        assert_eq!(
            latest_of(UpdateStage::Checking, false).after_welcome(false),
            [state(UpdateStage::Checking, false)]
        );

        // The window the service started gets the state and then the Focus, whatever the stage, a manual failure included.
        for (stage, manual) in [
            (UpdateStage::Checking, false),
            (UpdateStage::Downloading, true),
            (UpdateStage::UpToDate, false),
            (UpdateStage::Failed, true),
        ] {
            assert_eq!(
                latest_of(stage, manual).after_welcome(true),
                [state(stage, manual), focus.clone()],
                "{stage:?} manual={manual}"
            );
        }

        // An automatic check that already failed: the window the service started closes, another Portal gets the failure.
        let failed = latest_of(UpdateStage::Failed, false);
        assert_eq!(failed.after_welcome(true), [PortalEvent::Close]);
        assert_eq!(failed.after_welcome(false), [state(UpdateStage::Failed, false)]);
    }

    #[test]
    fn the_latest_state_can_be_marked_as_asked_for() {
        let mut latest = LatestState::default();
        assert_eq!(latest.shown(), None, "nothing is known before a check");
        latest.note(&PortalEvent::UpdateState(view_of(UpdateStage::Downloading, false)));

        let event = latest.shown().expect("a state is known");

        assert!(
            matches!(&event, PortalEvent::UpdateState(view) if view.manual && view.stage == UpdateStage::Downloading)
        );
        assert_eq!(
            latest.follow_up(),
            Some(event),
            "a Portal that comes later gets the marked state"
        );
    }

    #[test]
    fn the_latest_state_says_whether_a_package_is_in_the_cache() {
        let mut latest = LatestState::default();
        assert!(!latest.downloading(), "nothing is known before a check");
        for (stage, expected) in [
            (UpdateStage::Checking, false),
            (UpdateStage::Found, false),
            (UpdateStage::Downloading, true),
            (UpdateStage::Verifying, true),
            (UpdateStage::Installing, false),
            (UpdateStage::Failed, false),
            (UpdateStage::UpToDate, false),
        ] {
            latest.note(&PortalEvent::UpdateState(view_of(stage, false)));
            assert_eq!(latest.downloading(), expected, "{stage:?}");
        }
    }

    /// Reads the reports of a check until its Installing state arrived (at most [`WAIT`] for each report).
    fn read_until_installing(receiver: &mpsc::Receiver<UpdateReport>) -> Vec<UpdateReport> {
        let mut seen = Vec::new();
        loop {
            let item = receiver
                .recv_timeout(WAIT)
                .unwrap_or_else(|error| panic!("the Installing state arrives in time ({error}): {seen:?}"));
            let installing = matches!(&item, UpdateReport::State(view) if view.stage == UpdateStage::Installing);
            seen.push(item);
            if installing {
                return seen;
            }
        }
    }

    /// Asserts that no report arrives within `window`: the check waits for its installer.
    fn assert_quiet(receiver: &mpsc::Receiver<UpdateReport>, window: Duration, seen: &[UpdateReport]) {
        match receiver.recv_timeout(window) {
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            other => {
                panic!("nothing follows the Installing state while the installer runs, got {other:?} after {seen:?}")
            }
        }
    }

    #[test]
    fn a_verified_package_goes_to_the_runner_and_the_service_stays_while_it_runs() {
        for (kind, mode, args) in [
            (CheckKind::Manual, UpdateAutoType::CompleteSilent, vec!["--update"]),
            (CheckKind::Automatic, UpdateAutoType::SemiSilent, vec!["--update"]),
            (
                CheckKind::Automatic,
                UpdateAutoType::CompleteSilent,
                vec!["--update", "-s"],
            ),
        ] {
            let scratch = Scratch::new("update-handover");
            let bytes = package(30_000);
            let served = bytes.clone();
            let server = serve(RELEASE, &bytes, move |request| Route::ranged(&served, request));
            let runner = RecordingRunner::default();
            let _release = runner.release_on_drop();
            let mut snap = snapshot(false);
            snap.auto_type = mode;

            let (_module, receiver) = start_with(&scratch, &server, (bytes.len(), test_keys()), (kind, snap), &runner);
            let seen = read_until_installing(&receiver);
            // The process runs: nothing follows, no Failed state and no exit.
            assert_quiet(&receiver, Duration::from_millis(500), &seen);

            let runs = runner.runs.lock().expect("runs").clone();
            assert_eq!(runs.len(), 1, "{kind:?} {mode:?}: the installer started once: {seen:?}");
            let (installer_path, given, folder) = &runs[0];
            assert_eq!(given, &args, "{kind:?} {mode:?}");
            assert_eq!(
                installer_path.file_name().and_then(|name| name.to_str()),
                Some(installer().as_str())
            );
            assert!(
                installer_path.starts_with(scratch.0.join("Bundle")),
                "{installer_path:?}"
            );
            assert_eq!(
                installer_path.parent(),
                Some(folder.as_path()),
                "it works in the bundle folder"
            );
            assert_eq!(
                fs::read(installer_path).expect("the package"),
                bytes,
                "the verified file is the one started"
            );
            assert!(
                matches!(seen.last(), Some(UpdateReport::State(view)) if view.stage == UpdateStage::Installing),
                "Installing is the last report while the process runs: {seen:?}"
            );

            runner.release(0);
            let end = receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("the report after the end");
            assert!(
                matches!(&end, UpdateReport::State(view)
                    if view.stage == UpdateStage::Failed && view.failure == Some(UpdateFailure::InstallerNotStarted)),
                "{end:?}"
            );
            assert!(
                matches!(
                    receiver.recv_timeout(Duration::from_secs(5)),
                    Err(mpsc::RecvTimeoutError::Disconnected)
                ),
                "the thread ends"
            );
        }
    }

    #[test]
    fn an_installer_that_ends_before_it_closes_sucrose_reports_installer_not_started() {
        let scratch = Scratch::new("update-installer-ends");
        let bytes = package(30_000);
        let served = bytes.clone();
        let server = serve(RELEASE, &bytes, move |request| Route::ranged(&served, request));
        let runner = RecordingRunner::default();
        let _release = runner.release_on_drop();

        let (mut module, receiver) = start_with(
            &scratch,
            &server,
            (bytes.len(), test_keys()),
            (CheckKind::Manual, snapshot(false)),
            &runner,
        );
        let mut seen = read_until_installing(&receiver);
        assert_quiet(&receiver, Duration::from_millis(300), &seen);
        runner.release(1);
        loop {
            match receiver.recv_timeout(Duration::from_secs(5)) {
                Ok(item) => seen.push(item),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => panic!("the check ends after the installer: {seen:?}"),
            }
        }

        assert_eq!(
            states(&seen).last().expect("final"),
            &(UpdateStage::Failed, Some(UpdateFailure::InstallerNotStarted), None),
            "{seen:?}"
        );
        assert_eq!(
            files_under(&scratch.0.join("Bundle")).len(),
            1,
            "the verified package stays in the bundle folder"
        );
        // The module was freed: a new check starts.
        let log: Log = Arc::default();
        let (report, again) = collector();
        assert!(module.start(
            CheckKind::Automatic,
            snapshot(false),
            deps(&scratch, &log, Err(HttpError::Unreachable("offline".to_owned())), None),
            report
        ));
        let _ = collect_all(&again);
    }

    #[test]
    fn an_installer_that_does_not_start_reports_installer_not_started() {
        let scratch = Scratch::new("update-no-start");
        let bytes = package(30_000);
        let served = bytes.clone();
        let server = serve(RELEASE, &bytes, move |request| Route::ranged(&served, request));
        let runner = RecordingRunner {
            fail: true,
            ..RecordingRunner::default()
        };

        let seen = run_with(
            &scratch,
            &server,
            (bytes.len(), test_keys()),
            (CheckKind::Manual, snapshot(false)),
            &runner,
        );

        assert_eq!(runner.runs.lock().expect("runs").len(), 1, "the start was tried");
        let all = states(&seen);
        assert_eq!(
            all.last().expect("final"),
            &(UpdateStage::Failed, Some(UpdateFailure::InstallerNotStarted), None)
        );
        let failed_at = all.len() - 1;
        assert!(
            all[failed_at..].iter().all(|state| state.0 != UpdateStage::Installing),
            "no Installing state follows the failure"
        );
        assert_eq!(
            files_under(&scratch.0.join("Bundle")).len(),
            1,
            "the verified package is not deleted"
        );
    }

    #[test]
    fn an_unverified_package_never_reaches_the_runner() {
        // A tampered package.
        let scratch = Scratch::new("update-unverified-a");
        let signed = package(50_000);
        let mut served = signed.clone();
        served[20_000] ^= 1;
        let server = serve(RELEASE, &signed, move |request| Route::ranged(&served, request));
        let runner = RecordingRunner::default();

        let seen = run_with(
            &scratch,
            &server,
            (signed.len(), test_keys()),
            (CheckKind::Automatic, snapshot(false)),
            &runner,
        );

        assert!(runner.runs.lock().expect("runs").is_empty(), "{seen:?}");
        assert_eq!(
            states(&seen).last().expect("final"),
            &(UpdateStage::Failed, Some(UpdateFailure::VerificationFailed), None)
        );
        assert!(
            files_under(&scratch.0.join("Bundle")).is_empty(),
            "the bundle folder holds nothing"
        );
        assert!(
            states(&seen).iter().all(|state| state.0 != UpdateStage::Installing),
            "no installer stage for a refused package: {seen:?}"
        );

        // A `.sig` of a key the set does not hold.
        let scratch = Scratch::new("update-unverified-b");
        let bytes = package(10_000);
        let served = bytes.clone();
        let server = serve(RELEASE, &bytes, move |request| Route::ranged(&served, request));
        let runner = RecordingRunner::default();

        let seen = run_with(
            &scratch,
            &server,
            (bytes.len(), &[]),
            (CheckKind::Automatic, snapshot(false)),
            &runner,
        );

        assert!(runner.runs.lock().expect("runs").is_empty(), "{seen:?}");
        assert_eq!(
            states(&seen).last().expect("final"),
            &(UpdateStage::Failed, Some(UpdateFailure::VerificationFailed), None)
        );
        assert!(files_under(&scratch.0.join("Bundle")).is_empty());
    }

    #[test]
    fn update_state_is_false_after_start_and_exit() {
        // A host with no file: a state that is false already needs no write, so nothing is refused.
        let mut unsaved = SettingsHost::unsaved(Settings::default());
        reset_state(&mut unsaved);
        assert!(!unsaved.settings().update.state);

        // A host over a scratch folder: the state a crashed update left on goes off, at start and at exit.
        let scratch = Scratch::new("update-reset-state");
        let (mut host, _) = SettingsHost::open(&scratch.0, None);
        host.set_update_state(true).expect("stored");
        assert!(host.settings().update.state);
        reset_state(&mut host);
        assert!(!host.settings().update.state, "reset at start");
        host.set_update_state(true).expect("stored");
        reset_state(&mut host);
        assert!(!host.settings().update.state, "reset at exit");
        let (again, _) = SettingsHost::open(&scratch.0, None);
        assert!(!again.settings().update.state, "and saved");

        // Where nothing can be saved, the settings stay as they were.
        let mut settings = Settings::default();
        settings.update.state = true;
        let mut unsaved = SettingsHost::unsaved(settings);
        assert!(unsaved.set_update_state(false).is_err());
        assert!(unsaved.settings().update.state, "no file, no change");
    }

    #[test]
    fn an_automatic_check_posts_the_stored_auto_type() {
        let mut snap = snapshot(true);
        snap.auto_type = UpdateAutoType::UpdateSilent;
        let scratch = Scratch::new("update-automatic-post");
        let log: Log = Arc::default();
        let (report, receiver) = collector();
        let mut module = UpdateModule::new();
        assert!(module.start(
            CheckKind::Automatic,
            snap,
            deps(&scratch, &log, Ok(list("v26.12.1.1", true)), None),
            report
        ));

        let seen = collect_all(&receiver);

        assert_eq!(
            log.lock().expect("log").clone(),
            vec!["post:UpdateSilent:26.12.1.1", "fetch"]
        );
        assert!(
            seen.iter()
                .all(|item| !matches!(item, UpdateReport::State(view) if view.manual)),
            "an automatic check is not manual: {seen:?}"
        );
    }

    /// Starts `first` (held inside its read), then asks for `second`; returns whether `second` started, the log of its own deps and
    /// every report of the first check.
    fn overlapping(first: CheckKind, second: CheckKind) -> (bool, Vec<String>, Vec<UpdateReport>) {
        let scratch = Scratch::new("update-overlap");
        let log: Log = Arc::default();
        let (report, receiver) = collector();
        let (release, gate) = mpsc::channel();
        let mut module = UpdateModule::new();
        let mut snap = snapshot(false);
        snap.auto_type = UpdateAutoType::UpdateSilent;
        assert!(module.start(
            first,
            snap.clone(),
            deps(&scratch, &log, Ok(list("v26.12.1.1", true)), Some(gate)),
            Arc::clone(&report)
        ));
        let deadline = Instant::now() + WAIT;
        while !log.lock().expect("log").contains(&"fetch".to_owned()) {
            assert!(Instant::now() < deadline, "the first check reaches its read");
            thread::sleep(Duration::from_millis(5));
        }
        let second_log: Log = Arc::default();
        let started = module.start(second, snap, deps(&scratch, &second_log, Ok(Vec::new()), None), report);
        release.send(()).expect("release");
        let seen = collect_all(&receiver);
        let second_calls = second_log.lock().expect("log").clone();
        (started, second_calls, seen)
    }

    fn manual_flags(seen: &[UpdateReport]) -> Vec<bool> {
        seen.iter()
            .filter_map(|item| match item {
                UpdateReport::State(view) => Some(view.manual),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn an_automatic_check_during_a_manual_one_is_not_started() {
        let (started, second_calls, seen) = overlapping(CheckKind::Manual, CheckKind::Automatic);

        assert!(!started, "one module at a time");
        assert!(second_calls.is_empty(), "the second check did nothing");
        assert!(
            manual_flags(&seen).iter().all(|manual| *manual),
            "the running check stays manual: {seen:?}"
        );
    }

    #[test]
    fn a_manual_check_during_an_automatic_one_is_shown() {
        let (started, second_calls, seen) = overlapping(CheckKind::Automatic, CheckKind::Manual);

        assert!(!started, "one module at a time");
        assert!(second_calls.is_empty());
        let flags = manual_flags(&seen);
        assert_eq!(
            flags.first(),
            Some(&false),
            "the check began as an automatic one: {seen:?}"
        );
        assert_eq!(
            flags.last(),
            Some(&true),
            "its next state after the request is manual, so the window shows it and its errors: {seen:?}"
        );
    }

    #[cfg(feature = "update-trial")]
    #[test]
    fn the_update_trial_build_reads_the_local_server_and_the_test_keys() {
        assert_eq!(release_base(), "http://127.0.0.1:8787");
        assert!(
            std::ptr::eq(trusted_keys(), test_keys()),
            "the trial build verifies with the test keys"
        );
    }

    #[cfg(not(feature = "update-trial"))]
    #[test]
    fn a_default_build_reads_soferity_and_the_release_keys() {
        assert_eq!(release_base(), sucrose_store::SOFERITY);
        // Compare the keys, not the addresses: RELEASE_KEYS is a const, so a non-empty set has no single address.
        assert!(
            trusted_keys()
                .iter()
                .map(|key| key.public)
                .eq(keys::RELEASE_KEYS.iter().map(|key| key.public))
        );
    }

    #[cfg(not(feature = "update-trial"))]
    #[test]
    fn a_default_build_refuses_a_test_key_signature() {
        use sucrose_update::{naming::Extension, signature::Arch};

        let assets = vec![
            SignedAsset {
                name: installer(),
                size: 10,
                sha256: hex(b"installer"),
            },
            SignedAsset {
                name: installer_name(ArchToken::X64, RELEASE, Extension::Compressed),
                size: 20,
                sha256: hex(b"archive"),
            },
        ];
        let signed = sign(&test_seed(KeyRole::Active), RELEASE, Arch::X64, assets).to_json();

        // The positive control: the same file verifies against the active public key of the fixture.
        let own = [TrustedKey {
            role: KeyRole::Active,
            public: TEST_KEYS[0].public,
        }];
        assert!(verify::check_signature(signed.as_bytes(), &own, RELEASE, Arch::X64).is_ok());

        let refused = verify::check_signature(signed.as_bytes(), trusted_keys(), RELEASE, Arch::X64);
        assert!(
            refused.is_err(),
            "a test key signs nothing the product accepts: {refused:?}"
        );
    }

    /// The serve-update layout (the release list at `/v8/Kernel/Release`, the files at `/Release/<tag>/<name>` with Range) on a
    /// fixture server; the addresses in the list are built from the `Host` header of the request.
    #[cfg(feature = "update-trial")]
    #[test]
    fn a_trial_check_against_serve_update_reaches_installing() {
        let bytes = package(40_000);
        let sig = signature_file(RELEASE, &bytes);
        let served = bytes.clone();
        let sig_name = signature_name(ArchToken::X64, RELEASE);
        let server = FakeServer::start_handler(move |request| {
            let Some(host) = request.headers.get("host") else {
                return Route::status(400);
            };
            let files = format!("/Release/{TAG}/");
            if request.path == "/v8/Kernel/Release" {
                let base = format!("http://{host}{files}");
                Route::ok(list_at(
                    TAG,
                    Some((
                        &format!("{base}{}", installer()),
                        &format!("{base}{sig_name}"),
                        served.len(),
                    )),
                ))
            } else if request.path == format!("{files}{}", installer()) {
                Route::ranged(&served, request)
            } else if request.path == format!("{files}{sig_name}") {
                Route::ok(sig.clone())
            } else {
                Route::status(404)
            }
        });
        let scratch = Scratch::new("update-trial-check");
        let runner = RecordingRunner::default();
        let mut deps = UpdateDeps::http(
            &server.url(),
            Client::for_test(&server.url()),
            Some(scratch.0.join("Bundle")),
        );
        deps.runner = Box::new(runner.clone());
        deps.publisher = Box::new(FakePublisher(Ok(None)));
        deps.sink = Box::new(FakeSink {
            log: Log::default(),
            answer: Ok(200),
        });
        let (report, receiver) = collector();
        let mut module = UpdateModule::new();

        assert!(module.start(CheckKind::Manual, snapshot(false), deps, report));
        let seen = collect_all(&receiver);

        let runs = runner.runs.lock().expect("runs").clone();
        assert_eq!(runs.len(), 1, "the installer started once: {seen:?}");
        assert_eq!(fs::read(&runs[0].0).expect("the package"), bytes);
        let last_state = seen
            .iter()
            .rposition(|item| matches!(item, UpdateReport::State(_)))
            .expect("a state");
        assert!(
            matches!(&seen[last_state], UpdateReport::State(view) if view.stage == UpdateStage::Installing),
            "{seen:?}"
        );
    }

    #[cfg(not(feature = "update-trial"))]
    #[test]
    fn the_product_module_verifies_with_the_release_keys_only() {
        // Compare the keys, not the addresses: RELEASE_KEYS is a const, so a non-empty set has no single address.
        assert!(
            trusted_keys()
                .iter()
                .map(|key| key.public)
                .eq(keys::RELEASE_KEYS.iter().map(|key| key.public))
        );
        for trusted in trusted_keys() {
            for test in TEST_KEYS.iter() {
                assert_ne!(trusted.public, test.public, "a test key is trusted by the product");
            }
        }
    }
}
