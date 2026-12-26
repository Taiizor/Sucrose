//! The telemetry module (SVC-05, SVC-06, D-008, D-42): the one home of what the service sends to Soferity on its own.
//!
//! The module exists only while the person has answered the data question and allowed statistics
//! ([`privacy::may_send_statistics`]) or error reporting ([`privacy::may_write_reports`]): with the answer missing or both switches
//! off nothing here is created, no thread runs and nothing is sent. Inside the module each job follows its own switch: the posts below
//! only with statistics, the crash-report upload only with error reporting. It owns one thread of its own that posts one request at a time. Today it sends the Online heartbeat of the
//! legacy Reportdog: `Time` 1 at its start, then one post every interval, an interval of 120 to 149 seconds that is drawn once
//! per run (the legacy `OnlineTime` is a static random value used as the period of its timer), with `Time` equal to that interval.
//! A post that fails is not repeated; the next tick still comes.
//!
//! The Analytic post (05-58, legacy `SendAnalytic`) goes out right after the first Online post and then every 10 minutes until the
//! first success; after that the Analytic timer of this run is over (a restart of the module, the switch off and on, sends it again).
//! A network error or a 5xx keeps the 10-minute cadence; a 4xx is a rejection and the third one in a run stops the Analytic post
//! for good (the legacy code repeated every 10 minutes for ever, which a 422 never cures). The device (WMI; on macOS the interfaces, `sysctl` and
//! the platform's adapters) is read once per run
//! on the module's own thread, at the first Analytic try.
//!
//! The crash-report upload (05-59) scans `<data>/Cache/Report` at the module's start and every 60 s while error reporting is allowed
//! (a report of a renderer that crashed is picked up by the next scan) and sends each valid report once to
//! `POST /v8/Exception/Throw/<installation id>`. A 200 deletes the file; a file that cannot be read, does not pass the controller's rules
//! ([`sucrose_core::crash_report::CrashReport::validate`]) or is answered with a 4xx is deleted with one log line; a network error or a
//! 5xx keeps it for the next scan (and ends this scan). A report is sent at most once per run of the service: one whose delete failed is
//! remembered and only deleted again. With error reporting off or the answer missing the files wait untouched. When only one switch
//! changes while the module exists, the thread sees it at its next wake (at most 60 s later).
//!
//! The thread is stopped by a message on a channel: a stop during a post ends the module after that post and nothing after it.
//! The installation ID is never logged.

use std::{
    collections::HashSet,
    fs,
    hash::{BuildHasher, Hasher, RandomState},
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TryRecvError, bounded};
use sucrose_config::model::Settings;
use sucrose_core::{
    crash_report::{read_reports, report_dir},
    version::app_version,
};
use sucrose_http::{
    Client, HttpError,
    analytic::{self, AnalyticTelemetry},
    soferity::{self, DownloadPostError, OnlineTelemetry},
};
use sucrose_platform::PlatformError;
use sucrose_sysinfo::{DeviceLists, SysInfoError};

use crate::{
    analytic::{Device, analytic_payload, read_device},
    modules::{ModuleAction, module_off, start_module, wanted_action},
    privacy,
};

/// The module's name in the log.
pub const MODULE: &str = "telemetry";

/// The wait between two scans of the report folder (an assumed value: the legacy Reportdog watched the folder and waited 1 s).
const REPORT_PERIOD: Duration = Duration::from_secs(60);

/// The wait between two tries of the Analytic post (legacy `AnalyticTime`: 10 minutes).
const ANALYTIC_PERIOD: Duration = Duration::from_secs(10 * 60);

/// How many rejections (4xx answers) in one run stop the Analytic post.
const ANALYTIC_REJECTIONS: u32 = 3;

/// The shortest and the longest Online interval, in seconds (legacy `Randomise.Next(120, 150)`: the upper bound is exclusive).
const MIN_INTERVAL_SECONDS: u32 = 120;
const MAX_INTERVAL_SECONDS: u32 = 149;

/// The address every write of the module goes to (the store worker's Download and Search posts use it too, T-05-132). One place: the default build writes to Soferity; the `crash-test` feature
/// (verification only, built into `target/crash-test`) points the writes at the closed local address `https://127.0.0.1:9`, so
/// every send attempt fails locally and nothing reaches a server (SVC-05, D-31, 05-62).
pub const fn writes_base() -> &'static str {
    #[cfg(feature = "crash-test")]
    {
        "https://127.0.0.1:9"
    }
    #[cfg(not(feature = "crash-test"))]
    {
        sucrose_store::SOFERITY
    }
}

/// The writes the module makes; the seam the tests fake.
pub trait TelemetrySink: Send {
    /// One Online post for the installation `identity`; the status the server answered.
    fn post_online(&mut self, identity: &str, payload: &OnlineTelemetry) -> Result<u16, DownloadPostError>;

    /// One Analytic post for the installation `identity`; the status the server answered.
    fn post_analytic(&mut self, identity: &str, payload: &AnalyticTelemetry) -> Result<u16, DownloadPostError>;

    /// One Exception post for the installation `identity`: the JSON text of a validated crash report; the status the server answered.
    fn post_exception(&mut self, identity: &str, report: &[u8]) -> Result<u16, DownloadPostError>;
}

/// The real sink: one HTTP client of `sucrose-http` (https only, the legacy User-Agent) and [`writes_base`].
pub struct HttpSink {
    client: Client,
}

impl HttpSink {
    /// The real sink; `user_agent` is `General.UserAgent` (the client sends it only when it matches the server pattern).
    pub fn new(user_agent: &str) -> Self {
        Self {
            client: Client::new(Some(user_agent)),
        }
    }
}

impl TelemetrySink for HttpSink {
    fn post_online(&mut self, identity: &str, payload: &OnlineTelemetry) -> Result<u16, DownloadPostError> {
        soferity::post_online(&self.client, writes_base(), identity, payload)
    }

    fn post_analytic(&mut self, identity: &str, payload: &AnalyticTelemetry) -> Result<u16, DownloadPostError> {
        analytic::post_analytic(&self.client, writes_base(), identity, payload)
    }

    fn post_exception(&mut self, identity: &str, report: &[u8]) -> Result<u16, DownloadPostError> {
        soferity::post_exception(&self.client, writes_base(), identity, report)
    }
}

/// The interval of one run of the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedule {
    seconds: u32,
}

impl Schedule {
    /// Draws the interval of a new run: one value from 120 to 149 seconds, from a randomly keyed `RandomState` (no crate, nothing of
    /// the computer is read).
    pub fn draw() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u32(std::process::id());
        hasher.write_u128(nanos);
        let span = u64::from(MAX_INTERVAL_SECONDS - MIN_INTERVAL_SECONDS + 1);
        let offset = u32::try_from(hasher.finish() % span).unwrap_or(0);
        Self {
            seconds: MIN_INTERVAL_SECONDS + offset,
        }
    }

    /// The interval in seconds, which is also the `Time` of every post after the first.
    pub const fn seconds(self) -> u32 {
        self.seconds
    }

    /// The interval.
    pub const fn interval(self) -> Duration {
        Duration::from_secs(self.seconds as u64)
    }
}

/// What ended a wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wake {
    /// The interval passed.
    Elapsed,
    /// The module was told to stop (or its owner is gone).
    Stop,
}

/// How the module waits for its next tick; the seam the tests fake (a fake clock).
pub trait Pause: Send {
    /// Waits `span` or until `stop` carries a message or its sender is gone.
    fn wait(&mut self, stop: &Receiver<()>, span: Duration) -> Wake;
}

/// The real wait: the stop channel with a timeout of the interval, so the module needs no timer.
pub struct RealPause;

impl Pause for RealPause {
    fn wait(&mut self, stop: &Receiver<()>, span: Duration) -> Wake {
        match stop.recv_timeout(span) {
            Err(RecvTimeoutError::Timeout) => Wake::Elapsed,
            Ok(()) | Err(RecvTimeoutError::Disconnected) => Wake::Stop,
        }
    }
}

/// What the thread reads at every post: the installation ID its next post carries and the settings its next Analytic payload
/// is built from. Both follow the service's settings (see [`TelemetryHost::follow`]).
struct Shared {
    identity: Mutex<String>,
    settings: Mutex<Settings>,
}

/// Reads the computer for the Analytic payload; the real one asks the platform and the device lists ([`real_device`]). It runs once per run, on
/// the module's thread, at the first Analytic try.
pub type DeviceReader = fn() -> Device;

/// The running module: its thread, its stop channel and what its next post is built from.
pub struct TelemetryModule {
    stop: Sender<()>,
    shared: Arc<Shared>,
    /// Kept for the tests, which wait for the end of the thread; the service lets it go.
    #[cfg(test)]
    thread: Option<thread::JoinHandle<()>>,
}

impl TelemetryModule {
    /// Starts the thread; its first Online post (`Time` 1) goes out at once and the Analytic post right after it.
    ///
    /// # Errors
    ///
    /// The thread could not be started.
    #[cfg(test)]
    pub fn start(
        settings: &Settings,
        sink: Box<dyn TelemetrySink>,
        pause: Box<dyn Pause>,
        device: DeviceReader,
        schedule: Schedule,
    ) -> Result<Self, PlatformError> {
        Self::start_scanning(settings, sink, pause, device, schedule, None)
    }

    /// [`TelemetryModule::start`] that also uploads the crash reports found in `reports` while error reporting is allowed.
    ///
    /// # Errors
    ///
    /// The thread could not be started.
    pub fn start_scanning(
        settings: &Settings,
        sink: Box<dyn TelemetrySink>,
        pause: Box<dyn Pause>,
        device: DeviceReader,
        schedule: Schedule,
        reports: Option<PathBuf>,
    ) -> Result<Self, PlatformError> {
        let (stop, stopped) = bounded(1);
        let shared = Arc::new(Shared {
            identity: Mutex::new(settings.general.installation_id.clone()),
            settings: Mutex::new(settings.clone()),
        });
        let thread = thread::Builder::new()
            .name("telemetry".to_owned())
            .spawn({
                let shared = Arc::clone(&shared);
                move || run(sink, pause, device, schedule, &shared, &stopped, reports.as_deref())
            })
            .map_err(|error| PlatformError::Failed {
                context: "telemetry thread",
                message: error.to_string(),
            })?;
        // The service lets the thread go; it ends by the stop message.
        #[cfg(not(test))]
        let _ = thread;
        Ok(Self {
            stop,
            shared,
            #[cfg(test)]
            thread: Some(thread),
        })
    }

    /// Makes the next post carry `identity` (the person made a new installation ID).
    pub fn set_identity(&self, identity: &str) {
        let mut stored = self.shared.identity.lock().unwrap_or_else(PoisonError::into_inner);
        if *stored != identity {
            identity.clone_into(&mut stored);
        }
    }

    /// Makes the next Analytic payload follow `settings`.
    pub fn set_settings(&self, settings: &Settings) {
        let mut stored = self.shared.settings.lock().unwrap_or_else(PoisonError::into_inner);
        if *stored != *settings {
            stored.clone_from(settings);
        }
    }

    /// Tells the thread to end: a post that is under way finishes, nothing is sent after it. Does not wait.
    pub fn stop(self) {
        // Full means a stop is already waiting; disconnected means the thread is gone.
        let _ = self.stop.try_send(());
    }

    /// The thread, so a test can wait for its end.
    #[cfg(test)]
    fn take_thread(&mut self) -> thread::JoinHandle<()> {
        self.thread.take().expect("the thread is taken once")
    }
}

/// Whether the module was told to stop (or its owner is gone).
fn stopped(stop: &Receiver<()>) -> bool {
    !matches!(stop.try_recv(), Err(TryRecvError::Empty))
}

/// What the Analytic post does next.
enum AnalyticStep {
    /// Over for this run: sent, or stopped after three rejections.
    Done,
    /// Try again after [`ANALYTIC_PERIOD`].
    Retry,
}

/// The Analytic post's state inside one run: the rejections so far and the device, which is read at the first try.
#[derive(Default)]
struct AnalyticPost {
    rejections: u32,
    device: Option<Device>,
}

impl AnalyticPost {
    /// One try. A success ends the post for this run; a 4xx is a rejection and the third stops it; a network error, a 5xx and a
    /// payload the server would refuse (nothing was sent) wait for the next period. Nothing logged holds the payload or the ID.
    fn attempt(
        &mut self,
        sink: &mut dyn TelemetrySink,
        identity: &str,
        settings: &Settings,
        read: DeviceReader,
    ) -> AnalyticStep {
        let device = self.device.get_or_insert_with(read);
        let payload = analytic_payload(settings, device);
        match sink.post_analytic(identity, &payload) {
            Ok(status) => {
                tracing::info!(status, "analytic post");
                tracing::info!("analytic sent");
                AnalyticStep::Done
            }
            Err(DownloadPostError::NotSent(what)) => {
                tracing::warn!(what, "analytic post not sent, the next try comes in 10 minutes");
                AnalyticStep::Retry
            }
            Err(DownloadPostError::Http(HttpError::Status(status))) if (400..500).contains(&status) => {
                self.rejections += 1;
                tracing::warn!(status, rejections = self.rejections, "analytic post refused");
                if self.rejections >= ANALYTIC_REJECTIONS {
                    tracing::warn!(status, "analytic stopped after 3 rejections");
                    AnalyticStep::Done
                } else {
                    AnalyticStep::Retry
                }
            }
            Err(DownloadPostError::Http(error)) => {
                tracing::warn!(kind = ?error.kind(), "analytic post failed, the next try comes in 10 minutes");
                AnalyticStep::Retry
            }
        }
    }
}

/// The report files of this run of the service whose post was answered 200 but whose delete failed: they are only deleted again, never
/// sent again. One set for every module thread of the process, held for the whole of a scan, so a module that was dropped and made again
/// never sends a report twice and two threads never post the same file at once.
static SENT_REPORTS: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// Why a scan of the report folder ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScanEnd {
    /// Every file was dealt with, or the rest waits for the next scan.
    Done,
    /// The module was told to stop; the thread ends.
    Stopped,
}

/// Deletes `path` and says why in the log; `false` when the file stays.
fn delete_report(path: &Path, reason: &str, remove: &dyn Fn(&Path) -> io::Result<()>) -> bool {
    match remove(path) {
        Ok(()) => {
            tracing::info!(reason = %reason, "crash report deleted");
            true
        }
        Err(error) => {
            tracing::warn!(kind = ?error.kind(), "crash report cannot be deleted");
            false
        }
    }
}

/// One scan of `dir`: sends each valid report once and deletes what the rules say (see the module's text). `remove` is the delete, so a
/// test can make it fail. The stop message is looked at before every post.
fn scan_reports(
    dir: &Path,
    identity: &str,
    sink: &mut dyn TelemetrySink,
    stop: &Receiver<()>,
    remove: &dyn Fn(&Path) -> io::Result<()>,
) -> ScanEnd {
    let mut guard = SENT_REPORTS.lock().unwrap_or_else(PoisonError::into_inner);
    let sent = guard.get_or_insert_with(HashSet::new);
    let found = match read_reports(dir) {
        Ok(found) => found,
        Err(error) => {
            tracing::warn!(kind = ?error.kind(), "the crash report folder cannot be read");
            return ScanEnd::Done;
        }
    };
    // What is remembered only matters while its file is there (the files of this folder; another folder's are not this scan's to judge).
    sent.retain(|path| path.parent() != Some(dir) || found.valid.iter().any(|(valid, _)| valid == path));
    for path in &found.corrupt {
        delete_report(path, "unreadable", remove);
    }
    for (path, report) in found.valid {
        if sent.contains(&path) {
            if delete_report(&path, "sent", remove) {
                sent.remove(&path);
            }
            continue;
        }
        if let Err(field) = report.validate() {
            tracing::warn!(field, "crash report refused by the rules");
            delete_report(&path, "invalid", remove);
            continue;
        }
        let Ok(bytes) = serde_json::to_vec(&report) else {
            delete_report(&path, "invalid", remove);
            continue;
        };
        if stopped(stop) {
            return ScanEnd::Stopped;
        }
        match sink.post_exception(identity, &bytes) {
            Ok(status) => {
                tracing::info!(status, "exception post");
                sent.insert(path.clone());
                if delete_report(&path, "sent", remove) {
                    sent.remove(&path);
                }
            }
            Err(DownloadPostError::NotSent("identity")) => {
                tracing::warn!("exception post not sent, there is no usable installation id");
                break;
            }
            Err(DownloadPostError::NotSent(what)) => {
                tracing::warn!(what, "exception post not sent");
                delete_report(&path, "invalid", remove);
            }
            Err(DownloadPostError::Http(HttpError::Status(status))) if (400..500).contains(&status) => {
                tracing::info!(status, "exception post");
                delete_report(&path, "refused", remove);
            }
            Err(DownloadPostError::Http(error)) => {
                tracing::warn!(kind = ?error.kind(), "exception post failed, the report waits for the next scan");
                break;
            }
        }
    }
    ScanEnd::Done
}

/// The thread: the Online post, then the Analytic post, then a wait for whichever is due next, until told to stop. The stop is looked
/// at before every post. Each job follows its own switch, read from the settings at every turn: the Online post is due every interval
/// of the run and the Analytic post at the start and every 10 minutes until its first success (or its third rejection), only while
/// statistics are allowed (a gate that closes and opens again starts them over); the crash reports are scanned at the start and every 60
/// seconds, only while error reporting is allowed and the module has a report folder.
fn run(
    mut sink: Box<dyn TelemetrySink>,
    mut pause: Box<dyn Pause>,
    device: DeviceReader,
    schedule: Schedule,
    shared: &Shared,
    stop: &Receiver<()>,
    reports: Option<&Path>,
) {
    let version = app_version().to_string();
    let mut time = 1;
    let mut online_left = Duration::ZERO;
    let mut analytic_left = Some(Duration::ZERO);
    let mut analytic = AnalyticPost::default();
    let mut scan_left = Duration::ZERO;
    loop {
        if stopped(stop) {
            return;
        }
        let (statistics, reporting) = {
            let settings = shared.settings.lock().unwrap_or_else(PoisonError::into_inner);
            (
                privacy::may_send_statistics(&settings),
                reports.is_some() && privacy::may_write_reports(&settings),
            )
        };
        if statistics {
            if online_left.is_zero() {
                let id = shared.identity.lock().unwrap_or_else(PoisonError::into_inner).clone();
                let payload = OnlineTelemetry {
                    app_version: version.clone(),
                    time,
                };
                match sink.post_online(&id, &payload) {
                    Ok(status) => tracing::info!(status, "online post"),
                    Err(DownloadPostError::NotSent(what)) => tracing::warn!(what, "online post not sent"),
                    Err(DownloadPostError::Http(error)) => {
                        tracing::warn!(kind = ?error.kind(), "online post failed, the next tick comes");
                    }
                }
                time = schedule.seconds();
                online_left = schedule.interval();
            }
            if analytic_left == Some(Duration::ZERO) {
                if stopped(stop) {
                    return;
                }
                let id = shared.identity.lock().unwrap_or_else(PoisonError::into_inner).clone();
                let settings = shared.settings.lock().unwrap_or_else(PoisonError::into_inner).clone();
                analytic_left = match analytic.attempt(sink.as_mut(), &id, &settings, device) {
                    AnalyticStep::Done => None,
                    AnalyticStep::Retry => Some(ANALYTIC_PERIOD),
                };
            }
        } else {
            // Closed: when the gate opens again the Online post says 1 and the Analytic post is tried again.
            time = 1;
            online_left = Duration::ZERO;
            analytic_left = Some(Duration::ZERO);
            analytic = AnalyticPost::default();
        }
        if let (true, Some(dir)) = (reporting, reports) {
            if scan_left.is_zero() {
                let id = shared.identity.lock().unwrap_or_else(PoisonError::into_inner).clone();
                if scan_reports(dir, &id, sink.as_mut(), stop, &|path| fs::remove_file(path)) == ScanEnd::Stopped {
                    return;
                }
                scan_left = REPORT_PERIOD;
            }
        } else {
            scan_left = Duration::ZERO;
        }
        let mut span = None;
        if statistics {
            span = Some(analytic_left.map_or(online_left, |left| left.min(online_left)));
        }
        if reporting {
            span = Some(span.map_or(scan_left, |span: Duration| span.min(scan_left)));
        }
        let span = span.unwrap_or(REPORT_PERIOD);
        if pause.wait(stop, span) == Wake::Stop {
            return;
        }
        if statistics {
            online_left = online_left.saturating_sub(span);
            analytic_left = analytic_left.map(|left| left.saturating_sub(span));
        }
        if reporting {
            scan_left = scan_left.saturating_sub(span);
        }
    }
}

/// `lists` with the graphics adapters `names` where it has none of its own, as on macOS; an error stays the error.
fn with_platform_graphics(
    lists: Result<DeviceLists, SysInfoError>,
    names: Vec<String>,
) -> Result<DeviceLists, SysInfoError> {
    lists.map(|mut lists| {
        if lists.graphics.is_empty() {
            lists.graphics = names;
        }
        lists
    })
}

/// The real device read: the platform's SMBIOS names and the WMI lists; on macOS the graphics names are the platform's.
pub fn real_device() -> Device {
    let mut lists = sucrose_sysinfo::device_lists();
    if cfg!(target_os = "macos") {
        let adapters = sucrose_platform::current().gpu_adapters();
        lists = with_platform_graphics(lists, adapters.into_iter().map(|adapter| adapter.name).collect());
    }
    read_device(&sucrose_platform::device_names(), lists)
}

/// What the module is built from; the real one is [`real_parts`].
pub struct Parts {
    /// Where the posts go.
    pub sink: Box<dyn TelemetrySink>,
    /// How it waits.
    pub pause: Box<dyn Pause>,
    /// How the computer is read for the Analytic post.
    pub device: DeviceReader,
    /// The folder of the crash reports the module uploads; `None` where the OS reports no data folder.
    pub reports: Option<PathBuf>,
}

/// The real sink, the real wait and the real device read for these settings.
pub fn real_parts(settings: &Settings) -> Parts {
    Parts {
        sink: Box::new(HttpSink::new(&settings.general.user_agent)),
        pause: Box::new(RealPause),
        device: real_device,
        reports: report_dir(),
    }
}

/// The module's owner in the service: it follows the settings, so the module exists exactly while statistics or crash reports are allowed.
pub struct TelemetryHost {
    module: Option<TelemetryModule>,
    /// What the settings said when the owner last looked, so a start that failed is not retried (and logged) on every event.
    wanted: bool,
    parts: fn(&Settings) -> Parts,
}

impl TelemetryHost {
    /// At the start of the service: the module is built when statistics or crash reports are allowed, else `module off` is logged once.
    pub fn start(settings: &Settings) -> Self {
        Self::start_with(settings, real_parts)
    }

    fn start_with(settings: &Settings, parts: fn(&Settings) -> Parts) -> Self {
        let wanted = wanted(settings);
        let module = start_module(MODULE, wanted, || create(settings, parts));
        Self { module, wanted, parts }
    }

    /// Brings the module in step with the settings; called after every event of the loop. Only a change of the answer creates or
    /// drops the module, so a second identical change starts nothing.
    pub fn follow(&mut self, settings: &Settings) {
        let wanted = wanted(settings);
        if wanted == self.wanted {
            if let Some(module) = &self.module {
                module.set_identity(&settings.general.installation_id);
                module.set_settings(settings);
            }
            return;
        }
        self.wanted = wanted;
        match wanted_action(self.module.is_some(), wanted) {
            ModuleAction::Create => {
                self.module = start_module(MODULE, true, || create(settings, self.parts));
            }
            ModuleAction::Drop => {
                if let Some(module) = self.module.take() {
                    module.stop();
                }
                module_off(MODULE);
            }
            ModuleAction::Keep => {}
        }
    }

    /// Whether the module exists.
    #[cfg(test)]
    fn is_running(&self) -> bool {
        self.module.is_some()
    }
}

/// Whether the module is wanted: the person answered and allowed statistics or crash reports.
fn wanted(settings: &Settings) -> bool {
    privacy::may_send_statistics(settings) || privacy::may_write_reports(settings)
}

fn create(settings: &Settings, parts: fn(&Settings) -> Parts) -> Result<TelemetryModule, PlatformError> {
    let Parts {
        sink,
        pause,
        device,
        reports,
    } = parts(settings);
    TelemetryModule::start_scanning(settings, sink, pause, device, Schedule::draw(), reports)
}

#[cfg(test)]
mod tests {
    use std::{
        collections::{HashSet, VecDeque},
        fmt::Write as _,
        time::Instant,
    };

    use super::*;
    use crate::crash::test_support::{Scratch, sample_report};
    use crossbeam_channel::{select, unbounded};

    /// The tests of this module log through scoped collectors and start threads that log; run side by side they would race over
    /// which callsite a collector sees (the process-wide interest cache), so they take turns.
    fn serial() -> std::sync::MutexGuard<'static, ()> {
        static TURN: Mutex<()> = Mutex::new(());
        TURN.lock().unwrap_or_else(PoisonError::into_inner)
    }

    const ID: &str = "3d3b197b-1833-4444-906f-41ddf733783b";

    /// A device that needs no WMI: the module reads it at its first Analytic try.
    fn fake_device() -> Device {
        Device {
            model: "Model A".to_owned(),
            manufacturer: "Maker A".to_owned(),
            graphic_adapters: "Graphics A".to_owned(),
            network_adapters: "Network A".to_owned(),
            processors: "Processor A".to_owned(),
            cores: 4,
            processor_count: 8,
            total_memory: 8 * 1024 * 1024 * 1024,
            ui_language: Some("en-US".to_owned()),
        }
    }

    type Posts = Arc<Mutex<Vec<(String, OnlineTelemetry)>>>;

    /// The Analytic posts a fake sink saw: when (the sum of the waits so far), for which installation and what.
    type AnalyticLog = Arc<Mutex<Vec<(Duration, String, AnalyticTelemetry)>>>;

    /// Where a fake sink records its Analytic posts, and the waits of the fake clock it takes the time from.
    struct AnalyticWatch {
        log: AnalyticLog,
        spans: Arc<Mutex<Vec<Duration>>>,
    }

    /// Records every post and answers from a queue (200 when it is empty).
    struct FakeSink {
        posts: Posts,
        answers: VecDeque<Result<u16, DownloadPostError>>,
        analytic_answers: VecDeque<Result<u16, DownloadPostError>>,
        watch: Option<AnalyticWatch>,
    }

    impl FakeSink {
        fn new(posts: &Posts) -> Self {
            Self {
                posts: Arc::clone(posts),
                answers: VecDeque::new(),
                analytic_answers: VecDeque::new(),
                watch: None,
            }
        }

        /// Answers the Analytic posts from `answers` (200 when it is empty) and records them in `log`, timed by `spans`.
        fn with_analytic(
            mut self,
            answers: Vec<Result<u16, DownloadPostError>>,
            log: &AnalyticLog,
            spans: &Arc<Mutex<Vec<Duration>>>,
        ) -> Self {
            self.analytic_answers = answers.into();
            self.watch = Some(AnalyticWatch {
                log: Arc::clone(log),
                spans: Arc::clone(spans),
            });
            self
        }
    }

    impl TelemetrySink for FakeSink {
        fn post_online(&mut self, identity: &str, payload: &OnlineTelemetry) -> Result<u16, DownloadPostError> {
            self.posts
                .lock()
                .expect("posts")
                .push((identity.to_owned(), payload.clone()));
            self.answers.pop_front().unwrap_or(Ok(200))
        }

        fn post_analytic(&mut self, identity: &str, payload: &AnalyticTelemetry) -> Result<u16, DownloadPostError> {
            if let Some(watch) = &self.watch {
                let elapsed = watch.spans.lock().expect("spans").iter().sum();
                watch
                    .log
                    .lock()
                    .expect("analytic log")
                    .push((elapsed, identity.to_owned(), payload.clone()));
            }
            self.analytic_answers.pop_front().unwrap_or(Ok(200))
        }

        fn post_exception(&mut self, _identity: &str, _report: &[u8]) -> Result<u16, DownloadPostError> {
            Ok(200)
        }
    }

    /// A fake clock: every wait returns at once, `left` times, and then says stop; it records the spans asked for.
    struct FakeClock {
        left: u32,
        spans: Arc<Mutex<Vec<Duration>>>,
    }

    impl Pause for FakeClock {
        fn wait(&mut self, _stop: &Receiver<()>, span: Duration) -> Wake {
            self.spans.lock().expect("spans").push(span);
            if self.left == 0 {
                return Wake::Stop;
            }
            self.left -= 1;
            Wake::Elapsed
        }
    }

    /// A clock the test drives: a tick elapses the wait, the stop message (or no more ticks) ends it, and `seen_stop` says so.
    struct Ticked {
        ticks: Receiver<()>,
        seen_stop: Sender<()>,
    }

    impl Pause for Ticked {
        fn wait(&mut self, stop: &Receiver<()>, _span: Duration) -> Wake {
            select! {
                recv(self.ticks) -> tick => {
                    if tick.is_ok() {
                        return Wake::Elapsed;
                    }
                }
                recv(stop) -> _ => {}
            }
            let _ = self.seen_stop.send(());
            Wake::Stop
        }
    }

    fn wait_for(what: &str, condition: impl Fn() -> bool) {
        let start = Instant::now();
        while !condition() {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "timed out waiting for {what}"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn posted(posts: &Posts) -> usize {
        posts.lock().expect("posts").len()
    }

    fn settings(answered: bool, statistics: bool) -> Settings {
        let mut settings = Settings::default();
        settings.general.consent_answered = answered;
        settings.general.telemetry_data = statistics;
        settings.general.installation_id = ID.to_owned();
        settings
    }

    #[test]
    #[cfg(not(feature = "crash-test"))]
    fn the_default_build_writes_to_soferity() {
        assert_eq!(writes_base(), sucrose_store::SOFERITY);
    }

    #[test]
    #[cfg(feature = "crash-test")]
    fn the_crash_test_build_writes_to_the_closed_local_address() {
        assert_eq!(writes_base(), "https://127.0.0.1:9");
    }

    #[test]
    fn the_first_online_post_says_1_and_the_next_come_at_one_interval_drawn_once_in_120_to_149_seconds() {
        let _serial = serial();
        let posts = Posts::default();
        let spans = Arc::default();
        let schedule = Schedule::draw();
        let mut module = TelemetryModule::start(
            &settings(true, true),
            Box::new(FakeSink::new(&posts)),
            Box::new(FakeClock {
                left: 20,
                spans: Arc::clone(&spans),
            }),
            fake_device,
            schedule,
        )
        .expect("the thread starts");

        module.take_thread().join().expect("the thread ends");

        let posts = posts.lock().expect("posts");
        assert_eq!(posts.len(), 21, "the post at the start and one per tick");
        assert!(posts.iter().all(|(identity, _)| identity == ID));
        assert_eq!(posts[0].1.time, 1, "the first post says 1");
        let seconds = schedule.seconds();
        assert!((120..=149).contains(&seconds), "{seconds}");
        assert!(posts[1..].iter().all(|(_, payload)| payload.time == seconds));
        let spans = spans.lock().expect("spans");
        assert!(
            spans
                .iter()
                .all(|span| *span == Duration::from_secs(u64::from(seconds))),
            "one interval for the whole run: {spans:?}"
        );
        assert!(
            posts.iter().all(|(_, payload)| payload.validate().is_ok()),
            "what the server accepts"
        );

        let drawn: HashSet<u32> = (0..200).map(|_| Schedule::draw().seconds()).collect();
        assert!(drawn.len() > 1, "the interval is random per run: {drawn:?}");
        assert!(drawn.iter().all(|value| (120..=149).contains(value)));
    }

    /// Collects the info and warning events logged on the thread that runs [`lines_during`].
    #[derive(Default)]
    struct Collector(Arc<Mutex<Vec<String>>>);

    impl tracing::Subscriber for Collector {
        fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
            *metadata.level() <= tracing::Level::INFO
        }

        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }

        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

        fn event(&self, event: &tracing::Event<'_>) {
            let mut line = String::new();
            event.record(&mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                let _ = write!(line, "{}={value:?} ", field.name());
            });
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(line.trim_end().to_owned());
        }

        fn enter(&self, _: &tracing::span::Id) {}

        fn exit(&self, _: &tracing::span::Id) {}
    }

    fn lines_during<T>(run: impl FnOnce() -> T) -> (T, Vec<String>) {
        let collector = Collector::default();
        let lines = Arc::clone(&collector.0);
        let value = crate::test_log::with_subscriber(collector, run);
        let lines = lines.lock().unwrap_or_else(PoisonError::into_inner).clone();
        (value, lines)
    }

    /// Parts whose clock waits for the stop message, so the module stays quiet after its first post.
    fn quiet_parts(_: &Settings) -> Parts {
        let (_, ticks) = unbounded::<()>();
        let (seen_stop, _) = unbounded();
        Parts {
            sink: Box::new(FakeSink::new(&Posts::default())),
            pause: Box::new(Ticked { ticks, seen_stop }),
            device: fake_device,
            reports: None,
        }
    }

    #[test]
    fn the_telemetry_module_exists_only_while_answered_and_on() {
        let _serial = serial();
        for (answered, statistics) in [(false, true), (false, false), (true, false)] {
            let (host, lines) =
                lines_during(|| TelemetryHost::start_with(&settings(answered, statistics), quiet_parts));
            assert!(!host.is_running(), "answered={answered} statistics={statistics}");
            let off: Vec<_> = lines.iter().filter(|line| line.contains("module off")).collect();
            assert_eq!(off.len(), 1, "module off is logged once: {lines:?}");
            assert!(off[0].contains("telemetry"));
        }

        let (mut host, lines) = lines_during(|| TelemetryHost::start_with(&settings(true, true), quiet_parts));

        assert!(host.is_running());
        assert!(
            lines
                .iter()
                .any(|line| line.contains("module started") && line.contains("telemetry")),
            "{lines:?}"
        );
        // A second identical change starts no second module.
        let (_, lines) = lines_during(|| host.follow(&settings(true, true)));
        assert!(lines.is_empty(), "{lines:?}");

        // The answer going away drops it and logs module off; coming back creates it again.
        let (_, lines) = lines_during(|| host.follow(&settings(true, false)));
        assert!(!host.is_running());
        assert_eq!(
            lines.iter().filter(|line| line.contains("module off")).count(),
            1,
            "{lines:?}"
        );
        host.follow(&settings(true, false));
        assert!(!host.is_running());
        let (_, lines) = lines_during(|| host.follow(&settings(true, true)));
        assert!(host.is_running());
        assert!(lines.iter().any(|line| line.contains("module started")), "{lines:?}");
    }

    #[test]
    fn switching_statistics_off_stops_the_module_before_the_next_post() {
        let _serial = serial();
        let posts = Posts::default();
        let (tick, ticks) = unbounded();
        let (seen_stop, stopped) = unbounded();
        let mut module = TelemetryModule::start(
            &settings(true, true),
            Box::new(FakeSink::new(&posts)),
            Box::new(Ticked { ticks, seen_stop }),
            fake_device,
            Schedule::draw(),
        )
        .expect("the thread starts");
        let thread = module.take_thread();
        wait_for("the first post", || posted(&posts) == 1);
        tick.send(()).expect("a tick");
        wait_for("the second post", || posted(&posts) == 2);

        // What the owner does when the answer turns statistics off.
        module.stop();
        stopped
            .recv_timeout(Duration::from_secs(10))
            .expect("the module saw the stop");
        thread.join().expect("the thread ends");

        assert_eq!(posted(&posts), 2, "no post after the change");
        let _ = tick.send(());
        thread::sleep(Duration::from_millis(50));
        assert_eq!(posted(&posts), 2, "a late tick posts nothing");
    }

    /// A sink that holds its post until the test lets it go.
    struct GatedSink {
        entered: Sender<()>,
        release: Receiver<()>,
        posts: Posts,
    }

    impl TelemetrySink for GatedSink {
        fn post_online(&mut self, identity: &str, payload: &OnlineTelemetry) -> Result<u16, DownloadPostError> {
            self.posts
                .lock()
                .expect("posts")
                .push((identity.to_owned(), payload.clone()));
            let _ = self.entered.send(());
            let _ = self.release.recv_timeout(Duration::from_secs(10));
            Ok(200)
        }

        fn post_analytic(&mut self, _: &str, _: &AnalyticTelemetry) -> Result<u16, DownloadPostError> {
            Ok(200)
        }

        fn post_exception(&mut self, _: &str, _: &[u8]) -> Result<u16, DownloadPostError> {
            Ok(200)
        }
    }

    #[test]
    fn a_stop_during_a_post_ends_the_module_after_that_post_and_nothing_after_it() {
        let _serial = serial();
        let posts = Posts::default();
        let (entered, inside) = unbounded();
        let (release, held) = unbounded();
        let spans = Arc::default();
        let mut module = TelemetryModule::start(
            &settings(true, true),
            Box::new(GatedSink {
                entered,
                release: held,
                posts: Arc::clone(&posts),
            }),
            // Would tick at once, so only the stop keeps a second post away.
            Box::new(FakeClock { left: 5, spans }),
            fake_device,
            Schedule::draw(),
        )
        .expect("the thread starts");
        let thread = module.take_thread();
        inside
            .recv_timeout(Duration::from_secs(10))
            .expect("the first post is under way");

        module.stop();
        release.send(()).expect("let the post go");
        thread.join().expect("the thread ends");

        assert_eq!(posted(&posts), 1, "the post under way finished and nothing followed");
    }

    #[test]
    fn a_failed_online_post_is_not_repeated_and_the_next_tick_still_comes() {
        let _serial = serial();
        let posts = Posts::default();
        let mut sink = FakeSink::new(&posts);
        sink.answers
            .push_back(Err(DownloadPostError::Http(HttpError::Status(500))));
        sink.answers
            .push_back(Err(DownloadPostError::Http(HttpError::Unreachable("down".to_owned()))));
        let mut module = TelemetryModule::start(
            &settings(true, true),
            Box::new(sink),
            Box::new(FakeClock {
                left: 3,
                spans: Arc::default(),
            }),
            fake_device,
            Schedule::draw(),
        )
        .expect("the thread starts");

        module.take_thread().join().expect("the thread ends");

        let posts = posts.lock().expect("posts");
        assert_eq!(posts.len(), 4, "one post per tick, no repeat of the failed ones");
        assert_eq!(posts[0].1.time, 1);
        assert!(posts[1..].iter().all(|(_, payload)| payload.time >= 120));
    }

    #[test]
    fn a_new_installation_id_reaches_the_next_post() {
        let _serial = serial();
        let posts = Posts::default();
        let (tick, ticks) = unbounded();
        let (seen_stop, _stopped) = unbounded();
        let mut module = TelemetryModule::start(
            &settings(true, true),
            Box::new(FakeSink::new(&posts)),
            Box::new(Ticked { ticks, seen_stop }),
            fake_device,
            Schedule::draw(),
        )
        .expect("the thread starts");
        let thread = module.take_thread();
        wait_for("the first post", || posted(&posts) == 1);
        let other = "11111111-2222-4333-8444-555555555555";

        module.set_identity(other);
        tick.send(()).expect("a tick");
        wait_for("the second post", || posted(&posts) == 2);
        module.stop();
        thread.join().expect("the thread ends");

        let posts = posts.lock().expect("posts");
        assert_eq!(posts[0].0, ID);
        assert_eq!(posts[1].0, other);
    }

    fn rejected(status: u16) -> Result<u16, DownloadPostError> {
        Err(DownloadPostError::Http(HttpError::Status(status)))
    }

    fn unreachable_now() -> Result<u16, DownloadPostError> {
        Err(DownloadPostError::Http(HttpError::Unreachable("down".to_owned())))
    }

    fn analytic_times(log: &AnalyticLog) -> Vec<u64> {
        log.lock()
            .expect("analytic log")
            .iter()
            .map(|(elapsed, ..)| elapsed.as_secs())
            .collect()
    }

    #[test]
    fn analytic_is_sent_at_start_and_every_10_minutes_until_the_first_success() {
        let _serial = serial();
        let posts = Posts::default();
        let log = AnalyticLog::default();
        let spans = Arc::default();
        let sink = FakeSink::new(&posts).with_analytic(vec![unreachable_now(), rejected(503), Ok(200)], &log, &spans);
        let schedule = Schedule::draw();
        let mut module = TelemetryModule::start(
            &settings(true, true),
            Box::new(sink),
            Box::new(FakeClock {
                left: 60,
                spans: Arc::clone(&spans),
            }),
            fake_device,
            schedule,
        )
        .expect("the thread starts");

        module.take_thread().join().expect("the thread ends");

        // At the start (after the first Online post) and every 10 minutes, and nothing after the first success.
        assert_eq!(analytic_times(&log), [0, 600, 1200]);
        let log = log.lock().expect("analytic log");
        assert!(log.iter().all(|(_, identity, _)| identity == ID));
        for (_, _, payload) in log.iter() {
            assert_eq!(payload.validate(), Ok(()), "what the server accepts");
            assert!(payload.is_telemetry, "the post exists only with statistics on");
            assert_eq!(payload.user_name, "-");
            assert_eq!(payload.device_model, "Model A", "the device the module read");
        }
        let posts = posts.lock().expect("posts");
        assert!(
            posts.len() > 20,
            "the Online ticks go on after the first Analytic success"
        );
        assert_eq!(posts[0].1.time, 1);
        let spans = spans.lock().expect("spans");
        let interval = Duration::from_secs(u64::from(schedule.seconds()));
        assert!(spans.iter().all(|span| *span <= interval), "{spans:?}");
        assert!(
            spans.iter().rev().take(40).all(|span| *span == interval),
            "after the success only the Online wait is left"
        );
    }

    #[test]
    fn analytic_stops_after_three_rejections_and_logs_once() {
        let _serial = serial();
        let posts = Posts::default();
        let log = AnalyticLog::default();
        let spans = Arc::default();
        let sink = FakeSink::new(&posts).with_analytic((0..10).map(|_| rejected(422)).collect(), &log, &spans);
        // The sink's clock is the run's clock: the spans are shared.
        let shared_spans: Arc<Mutex<Vec<Duration>>> = Arc::clone(&spans);
        let shared = Shared {
            identity: Mutex::new(ID.to_owned()),
            settings: Mutex::new(settings(true, true)),
        };
        let (_keep, stopped) = bounded::<()>(1);

        let ((), lines) = lines_during(|| {
            run(
                Box::new(sink),
                Box::new(FakeClock {
                    left: 40,
                    spans: shared_spans,
                }),
                fake_device,
                Schedule::draw(),
                &shared,
                &stopped,
                None,
            );
        });

        assert_eq!(analytic_times(&log), [0, 600, 1200], "three tries, then no more");
        let stops: Vec<_> = lines
            .iter()
            .filter(|line| line.contains("analytic stopped after 3 rejections"))
            .collect();
        assert_eq!(stops.len(), 1, "one line: {lines:?}");
        assert!(stops[0].contains("status=422"), "{}", stops[0]);
        assert!(!lines.iter().any(|line| line.contains("analytic sent")), "{lines:?}");
        assert!(
            !lines.iter().any(|line| line.contains(ID) || line.contains("Model A")),
            "no ID and no payload in the log: {lines:?}"
        );
        assert!(posted(&posts) > 30, "the Online ticks go on");
    }

    #[test]
    fn analytic_retries_network_errors_and_5xx_with_the_legacy_cadence() {
        let _serial = serial();
        let posts = Posts::default();
        let log = AnalyticLog::default();
        let spans = Arc::default();
        // Only the two 4xx answers count as rejections (two is below the limit), so the run goes on to the success.
        let sink = FakeSink::new(&posts).with_analytic(
            vec![
                unreachable_now(),
                rejected(500),
                rejected(429),
                rejected(503),
                rejected(404),
                Err(DownloadPostError::Http(HttpError::Io("reset".to_owned()))),
                Ok(200),
            ],
            &log,
            &spans,
        );
        let shared = Shared {
            identity: Mutex::new(ID.to_owned()),
            settings: Mutex::new(settings(true, true)),
        };
        let (_keep, stopped) = bounded::<()>(1);

        let ((), lines) = lines_during(|| {
            run(
                Box::new(sink),
                Box::new(FakeClock {
                    left: 80,
                    spans: Arc::clone(&spans),
                }),
                fake_device,
                Schedule::draw(),
                &shared,
                &stopped,
                None,
            );
        });

        assert_eq!(analytic_times(&log), [0, 600, 1200, 1800, 2400, 3000, 3600]);
        assert!(!lines.iter().any(|line| line.contains("analytic stopped")), "{lines:?}");
        assert!(lines.iter().any(|line| line.contains("analytic sent")), "{lines:?}");
    }

    #[test]
    fn a_restarted_module_sends_the_analytic_post_again() {
        let _serial = serial();
        for _ in 0..2 {
            let posts = Posts::default();
            let log = AnalyticLog::default();
            let spans = Arc::default();
            let sink = FakeSink::new(&posts).with_analytic(Vec::new(), &log, &spans);
            let shared = Shared {
                identity: Mutex::new(ID.to_owned()),
                settings: Mutex::new(settings(true, true)),
            };
            let (_keep, stopped) = bounded::<()>(1);

            run(
                Box::new(sink),
                Box::new(FakeClock {
                    left: 12,
                    spans: Arc::clone(&spans),
                }),
                fake_device,
                Schedule::draw(),
                &shared,
                &stopped,
                None,
            );

            assert_eq!(analytic_times(&log), [0], "one post per run, none after the success");
        }
    }

    // The crash-report upload (05-59).

    type ExceptionPosts = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

    /// How a fake sink answers an Exception post: by the message of the exception in the report.
    type Answer = Box<dyn FnMut(&str) -> Result<u16, DownloadPostError> + Send>;

    /// Records every Exception post (the identity and the bytes) and answers through `answer`; the other posts are accepted.
    struct ExceptionSink {
        posts: ExceptionPosts,
        answer: Answer,
    }

    impl ExceptionSink {
        fn new(posts: &ExceptionPosts, answer: Answer) -> Self {
            Self {
                posts: Arc::clone(posts),
                answer,
            }
        }

        fn accepting(posts: &ExceptionPosts) -> Self {
            Self::new(posts, Box::new(|_| Ok(200)))
        }
    }

    impl TelemetrySink for ExceptionSink {
        fn post_online(&mut self, _: &str, _: &OnlineTelemetry) -> Result<u16, DownloadPostError> {
            Ok(200)
        }

        fn post_analytic(&mut self, _: &str, _: &AnalyticTelemetry) -> Result<u16, DownloadPostError> {
            Ok(200)
        }

        fn post_exception(&mut self, identity: &str, report: &[u8]) -> Result<u16, DownloadPostError> {
            self.posts
                .lock()
                .expect("posts")
                .push((identity.to_owned(), report.to_vec()));
            let value: serde_json::Value = serde_json::from_slice(report).expect("the report is JSON");
            let message = value["Exception"]["Message"].as_str().unwrap_or_default().to_owned();
            (self.answer)(&message)
        }
    }

    /// A report with this id and exception message, written into `dir`.
    fn saved(dir: &Path, id: &str, message: &str) -> PathBuf {
        let mut report = sample_report();
        report.id = id.to_owned();
        report.exception = sucrose_core::crash_report::exception_object(message, "src/a.rs:1:2", "0: a");
        sucrose_core::crash_report::write_report(dir, &report).expect("written")
    }

    fn never_stopped() -> (Sender<()>, Receiver<()>) {
        bounded(1)
    }

    fn really_remove(path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }

    fn id_of(number: u32) -> String {
        format!("aaaaaaaa-0000-4000-8000-{number:012}")
    }

    /// Settings of a module that uploads crash reports: answered, error reporting on, statistics as given.
    fn reporting_settings(statistics: bool) -> Settings {
        let mut settings = settings(true, statistics);
        settings.general.exception_data = true;
        settings
    }

    #[test]
    fn a_saved_report_is_sent_once_and_deleted() {
        let scratch = Scratch::new("sent-once");
        let posts = ExceptionPosts::default();
        let report = sample_report();
        let path = sucrose_core::crash_report::write_report(&scratch.0, &report).expect("written");
        let (_keep, stop) = never_stopped();
        let mut sink = ExceptionSink::accepting(&posts);

        assert_eq!(
            scan_reports(&scratch.0, ID, &mut sink, &stop, &really_remove),
            ScanEnd::Done
        );

        {
            let posts = posts.lock().expect("posts");
            assert_eq!(posts.len(), 1);
            assert_eq!(posts[0].0, ID, "the post carries the installation id");
            let sent: sucrose_core::crash_report::CrashReport = serde_json::from_slice(&posts[0].1).expect("a report");
            assert_eq!(sent, report);
        }
        assert!(!path.exists(), "deleted after the 200");
        assert_eq!(
            scan_reports(&scratch.0, ID, &mut sink, &stop, &really_remove),
            ScanEnd::Done
        );
        assert_eq!(posted_exceptions(&posts), 1, "a second scan finds nothing to send");

        // Through the module: one report, three scans, one post.
        let again = saved(&scratch.0, &id_of(9), "again");
        let module_posts = ExceptionPosts::default();
        let mut module = TelemetryModule::start_scanning(
            &reporting_settings(false),
            Box::new(ExceptionSink::accepting(&module_posts)),
            Box::new(FakeClock {
                left: 2,
                spans: Arc::default(),
            }),
            fake_device,
            Schedule::draw(),
            Some(scratch.0.clone()),
        )
        .expect("the thread starts");
        module.take_thread().join().expect("the thread ends");
        assert_eq!(posted_exceptions(&module_posts), 1);
        assert!(!again.exists());
    }

    fn posted_exceptions(posts: &ExceptionPosts) -> usize {
        posts.lock().expect("posts").len()
    }

    #[test]
    fn a_report_whose_delete_failed_is_not_sent_twice_in_one_run() {
        let scratch = Scratch::new("delete-failed");
        let posts = ExceptionPosts::default();
        let path = saved(&scratch.0, &id_of(1), "stays");
        let (_keep, stop) = never_stopped();
        let mut sink = ExceptionSink::accepting(&posts);

        scan_reports(&scratch.0, ID, &mut sink, &stop, &|_| {
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        });
        assert_eq!(posted_exceptions(&posts), 1);
        assert!(path.exists(), "the delete failed");

        scan_reports(&scratch.0, ID, &mut sink, &stop, &|_| {
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        });
        assert_eq!(posted_exceptions(&posts), 1, "found again, not sent again");

        scan_reports(&scratch.0, ID, &mut sink, &stop, &really_remove);
        assert_eq!(posted_exceptions(&posts), 1, "only deleted");
        assert!(!path.exists());
    }

    #[test]
    fn an_unreadable_or_refused_report_is_deleted_and_a_network_error_keeps_it() {
        let _serial = serial();
        let scratch = Scratch::new("rules");
        let posts = ExceptionPosts::default();
        let (_keep, stop) = never_stopped();
        fs::write(scratch.0.join("broken.json"), b"{ not json").expect("write");
        let refused = saved(&scratch.0, &id_of(1), "refused");
        let invalid = {
            let mut report = sample_report();
            report.id = id_of(2);
            report.app_name = String::new();
            sucrose_core::crash_report::write_report(&scratch.0, &report).expect("written")
        };
        let flaky = saved(&scratch.0, &id_of(3), "flaky");
        let later = saved(&scratch.0, &id_of(4), "later");
        let mut flaky_answers: VecDeque<Result<u16, DownloadPostError>> = VecDeque::from([
            Err(DownloadPostError::Http(HttpError::Status(503))),
            Err(DownloadPostError::Http(HttpError::Unreachable("down".to_owned()))),
        ]);
        let mut sink = ExceptionSink::new(
            &posts,
            Box::new(move |message| match message {
                "refused" => Err(DownloadPostError::Http(HttpError::Status(422))),
                "flaky" => flaky_answers.pop_front().unwrap_or(Ok(200)),
                _ => Ok(200),
            }),
        );

        let (_, lines) = lines_during(|| scan_reports(&scratch.0, ID, &mut sink, &stop, &really_remove));

        assert!(
            !scratch.0.join("broken.json").exists(),
            "a file that cannot be read is deleted"
        );
        assert!(!refused.exists(), "a 4xx deletes the report");
        assert!(!invalid.exists(), "a report the rules refuse is deleted, never sent");
        assert!(
            flaky.exists() && later.exists(),
            "a 5xx keeps the report and ends the scan"
        );
        assert_eq!(
            posted_exceptions(&posts),
            2,
            "the refused one and the first try of the flaky one"
        );
        for reason in ["unreadable", "refused", "invalid"] {
            assert!(
                lines
                    .iter()
                    .any(|line| line.contains("crash report deleted") && line.contains(&format!("reason={reason}"))),
                "{reason}: {lines:?}"
            );
        }
        assert!(
            lines
                .iter()
                .any(|line| line.contains("exception post") && line.contains("status=422"))
        );

        scan_reports(&scratch.0, ID, &mut sink, &stop, &really_remove);
        assert!(flaky.exists() && later.exists(), "a network error keeps it too");
        assert_eq!(posted_exceptions(&posts), 3);

        scan_reports(&scratch.0, ID, &mut sink, &stop, &really_remove);
        assert!(!flaky.exists() && !later.exists(), "the next scan sends both");
        assert_eq!(posted_exceptions(&posts), 5);
    }

    #[test]
    fn reports_wait_while_reporting_is_off_or_unanswered() {
        let scratch = Scratch::new("waits");
        let waiting = saved(&scratch.0, &id_of(1), "waiting");
        let corrupt = scratch.0.join("broken.json");
        fs::write(&corrupt, b"{ not json").expect("write");
        let mut off = settings(true, true);
        off.general.exception_data = false;
        let mut unanswered = settings(false, true);
        unanswered.general.exception_data = true;
        for (what, settings) in [("switch off", off), ("unanswered", unanswered)] {
            let posts = ExceptionPosts::default();
            let mut module = TelemetryModule::start_scanning(
                &settings,
                Box::new(ExceptionSink::accepting(&posts)),
                Box::new(FakeClock {
                    left: 3,
                    spans: Arc::default(),
                }),
                fake_device,
                Schedule::draw(),
                Some(scratch.0.clone()),
            )
            .expect("the thread starts");
            module.take_thread().join().expect("the thread ends");
            assert_eq!(posted_exceptions(&posts), 0, "{what}: nothing is sent");
            assert!(waiting.exists() && corrupt.exists(), "{what}: nothing is deleted");
        }
    }

    #[test]
    fn reports_are_scanned_at_the_start_and_every_60_seconds() {
        let scratch = Scratch::new("cadence");
        let waiting = saved(&scratch.0, &id_of(1), "waiting");
        let posts = ExceptionPosts::default();
        let spans = Arc::default();
        let mut module = TelemetryModule::start_scanning(
            &reporting_settings(false),
            // The network is down, so the report stays and every scan sends it again.
            Box::new(ExceptionSink::new(
                &posts,
                Box::new(|_| Err(DownloadPostError::Http(HttpError::Unreachable("down".to_owned())))),
            )),
            Box::new(FakeClock {
                left: 3,
                spans: Arc::clone(&spans),
            }),
            fake_device,
            Schedule::draw(),
            Some(scratch.0.clone()),
        )
        .expect("the thread starts");
        module.take_thread().join().expect("the thread ends");

        assert_eq!(
            posted_exceptions(&posts),
            4,
            "one scan at the start and one per 60 s tick"
        );
        assert!(waiting.exists());
        let spans = spans.lock().expect("spans");
        assert!(spans.iter().all(|span| *span == Duration::from_secs(60)), "{spans:?}");
        assert_eq!(spans.len(), 4);

        // With statistics on too the waits never pass 60 s, and the Online post keeps its own interval.
        let online = Posts::default();
        let spans = Arc::default();
        let mut module = TelemetryModule::start_scanning(
            &reporting_settings(true),
            Box::new(FakeSink::new(&online)),
            Box::new(FakeClock {
                left: 6,
                spans: Arc::clone(&spans),
            }),
            fake_device,
            Schedule::draw(),
            Some(scratch.0.clone()),
        )
        .expect("the thread starts");
        module.take_thread().join().expect("the thread ends");
        assert!(
            spans
                .lock()
                .expect("spans")
                .iter()
                .all(|span| *span <= Duration::from_secs(60))
        );
        assert!(posted(&online) >= 1, "the Online post still goes out");
    }

    #[test]
    fn the_module_exists_while_statistics_or_crash_reports_are_allowed() {
        let _serial = serial();
        let only_reports = reporting_settings(false);
        let (mut host, _) = lines_during(|| TelemetryHost::start_with(&only_reports, quiet_parts));
        assert!(host.is_running(), "crash reports alone keep the module");

        let mut neither = only_reports.clone();
        neither.general.exception_data = false;
        host.follow(&neither);
        assert!(!host.is_running());

        let mut unanswered = only_reports;
        unanswered.general.consent_answered = false;
        let (host, _) = lines_during(|| TelemetryHost::start_with(&unanswered, quiet_parts));
        assert!(!host.is_running(), "nothing before the answer");
    }

    /// 06-57: macOS lists no video controller of its own, so the names of the platform's adapters go out.
    #[test]
    fn the_graphics_names_come_from_the_platform_where_the_list_has_none() {
        let names = vec!["Adapter A".to_owned(), "Adapter B".to_owned()];
        let lists = DeviceLists {
            graphics: Vec::new(),
            networks: vec!["Network A".to_owned()],
            processors: vec!["Processor A".to_owned()],
            cores: 8,
        };
        assert_eq!(
            with_platform_graphics(Ok(lists.clone()), names.clone()),
            Ok(DeviceLists {
                graphics: names.clone(),
                ..lists.clone()
            })
        );

        let own = DeviceLists {
            graphics: vec!["Adapter C".to_owned()],
            ..lists
        };
        assert_eq!(
            with_platform_graphics(Ok(own.clone()), names.clone()),
            Ok(own),
            "a filled list keeps its own"
        );

        let error = SysInfoError::Unsupported("the device lists");
        assert_eq!(
            with_platform_graphics(Err(error.clone()), names),
            Err(error),
            "an error stays the error"
        );
    }
}
