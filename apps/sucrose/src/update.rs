//! The update module of the service (SVC-03, SVC-06): the check for updates and its Update post.
//!
//! The module exists only while a check runs (D-008): `PortalRequest::CheckForUpdates` starts one thread, which tells the Portal
//! where the check is ([`UpdateReport::State`]), asks the service loop to save `Update.Time` ([`UpdateReport::SaveTime`]; the loop is
//! the only settings writer, D-032), sends the legacy Update post when the person answered the data question and allowed
//! statistics (D-42), reads the release list and chooses with [`sucrose_update::release::choose`]. Then the thread ends.
//!
//! The two things that leave the machine are behind traits ([`UpdateSink`], [`ReleaseSource`]) so tests never touch a network;
//! only [`UpdateDeps::product`] builds the real ones, and only the service calls it. No line here names the installation ID.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::SystemTime,
};

use sucrose_config::model::Settings;
use sucrose_core::{
    settings::{UpdateChannelType, UpdateExtensionType},
    version::{LegacyVersion, app_version},
};
use sucrose_http::{
    Client, HttpError,
    soferity::{DownloadPostError, UpdateTelemetry, post_update},
};
use sucrose_ipc::portal::{PortalEvent, UpdateFailure, UpdateStage, UpdateView};
use sucrose_platform::{PlatformError, local_date_time};
use sucrose_update::{
    naming::{ArchToken, Extension, this_build_arch},
    release::{Channel, Choice, choose, parse_releases},
};

use crate::{
    modules::{module_off, start_module},
    privacy,
    settings_host::SettingsHost,
    telemetry::writes_base,
};

/// The name of the module in the log.
pub const MODULE: &str = "update";

/// The most bytes of the release list that are read (the live list of six releases is about 22 KiB).
const RELEASE_CAP: u64 = 4 * 1024 * 1024;

/// Why a check runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckKind {
    /// The person asked for it: the Portal's Check for Updates or the tray item.
    Manual,
}

impl CheckKind {
    /// The `UpdateAutoType` name the Update post carries (legacy `StepNetwork`): `Visible` for a check the person asked for.
    const fn post_name(self) -> &'static str {
        match self {
            Self::Manual => "Visible",
        }
    }

    /// The word of the log line.
    const fn log_name(self) -> &'static str {
        match self {
            Self::Manual => "manual",
        }
    }

    /// Whether the person asked for the check.
    const fn manual(self) -> bool {
        matches!(self, Self::Manual)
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
}

impl ReleaseSource for HttpReleaseSource {
    fn fetch(&mut self) -> Result<Vec<u8>, HttpError> {
        let url = format!("{}/v8/Kernel/Release", sucrose_store::SOFERITY);
        self.client.get_bytes(&url, RELEASE_CAP)
    }
}

/// What a check talks to.
pub struct UpdateDeps {
    /// Where the Update post goes.
    pub sink: Box<dyn UpdateSink>,
    /// Where the release list comes from.
    pub source: Box<dyn ReleaseSource>,
}

impl UpdateDeps {
    /// The real sink and source of the product; `user_agent` is `General.UserAgent`. Only the service calls it.
    pub fn product(user_agent: &str) -> Self {
        let client = Client::new(Some(user_agent));
        Self {
            sink: Box::new(HttpUpdateSink { client: client.clone() }),
            source: Box::new(HttpReleaseSource { client }),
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
}

/// Where the thread of a check puts its reports (the service sends them to its loop).
pub type Report = Arc<dyn Fn(UpdateReport) + Send + Sync>;

/// The update module: it holds nothing while no check runs.
#[derive(Default)]
pub struct UpdateModule {
    running: Arc<AtomicBool>,
}

impl UpdateModule {
    /// A module with no check running.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a check on a thread of its own; returns `false` when one runs already (it answers both, the log says so) or the
    /// thread could not be created.
    pub fn start(&mut self, kind: CheckKind, snapshot: Snapshot, deps: UpdateDeps, report: Report) -> bool {
        if self.running.swap(true, Ordering::AcqRel) {
            tracing::info!("update check already running");
            return false;
        }
        let guard = RunGuard(Arc::clone(&self.running));
        let started = start_module(MODULE, true, move || {
            thread::Builder::new()
                .name("update".to_owned())
                .spawn(move || run_check(kind, &snapshot, deps, &*report, guard))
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

fn view(stage: UpdateStage, version: Option<String>, failure: Option<UpdateFailure>, kind: CheckKind) -> UpdateView {
    UpdateView {
        stage,
        version,
        done: 0,
        total: 0,
        failure,
        manual: kind.manual(),
    }
}

/// The body of the thread.
fn run_check(kind: CheckKind, snapshot: &Snapshot, deps: UpdateDeps, report: &dyn Fn(UpdateReport), guard: RunGuard) {
    tracing::info!(kind = kind.log_name(), "update check started");
    report(UpdateReport::State(view(UpdateStage::Checking, None, None, kind)));
    match check_time() {
        Some(time) => report(UpdateReport::SaveTime(time)),
        None => tracing::warn!("the time of the check cannot be shown, Update.Time is left as it is"),
    }
    let end = check(kind, snapshot, deps);
    tracing::info!(result = %end.log_text(), "update check");
    // The module is off before its last word, so a Portal that sees the answer can ask again at once.
    drop(guard);
    module_off(MODULE);
    report(UpdateReport::State(end.into_view(kind)));
}

/// How a check ended.
enum Ended {
    UpToDate(LegacyVersion),
    Found(LegacyVersion),
    Failed(UpdateFailure),
}

impl Ended {
    fn log_text(&self) -> String {
        match self {
            Self::UpToDate(version) => format!("up-to-date {version}"),
            Self::Found(version) => format!("found {version}"),
            Self::Failed(failure) => format!("failed {failure:?}"),
        }
    }

    fn into_view(self, kind: CheckKind) -> UpdateView {
        match self {
            Self::UpToDate(version) => view(UpdateStage::UpToDate, Some(version.to_string()), None, kind),
            Self::Found(version) => view(UpdateStage::Found, Some(version.to_string()), None, kind),
            Self::Failed(failure) => view(UpdateStage::Failed, None, Some(failure), kind),
        }
    }
}

/// The check itself: the Update post (once, when allowed), then the read and the choice.
fn check(kind: CheckKind, snapshot: &Snapshot, mut deps: UpdateDeps) -> Ended {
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
        Choice::Update { version, .. } => Ended::Found(version),
        Choice::NoAssetForArch => Ended::Failed(UpdateFailure::NoInstallerForArch),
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
        update_auto_type: kind.post_name().to_owned(),
    };
    match sink.post_update(&snapshot.identity, &payload) {
        Ok(status) => tracing::info!(status, "update post"),
        Err(DownloadPostError::NotSent(what)) => tracing::info!(reason = what, "update post skipped"),
        Err(DownloadPostError::Http(error)) => tracing::info!(reason = %error, "update post failed"),
    }
}

/// Applies what the thread of a check reported on the service loop, the only settings writer (D-032): the time is saved, and
/// the event for the Portal, if there is one, is returned.
pub fn handle_report(host: &mut SettingsHost, report: UpdateReport) -> Option<PortalEvent> {
    match report {
        UpdateReport::State(view) => Some(PortalEvent::UpdateState(view)),
        UpdateReport::SaveTime(time) => {
            if let Err(reason) = host.update(move |settings| apply_time(settings, time)) {
                tracing::warn!(reason, "the update check time was not saved");
            }
            None
        }
    }
}

/// Stores the time of a check as `Update.Time`.
fn apply_time(settings: &mut Settings, time: String) {
    settings.update.time = time;
}

/// The check time as the settings keep it: the local time of the OS (legacy `DateTime.Now` text), or `None` when it cannot be shown.
fn check_time() -> Option<String> {
    local_date_time(SystemTime::now())
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{Mutex, mpsc},
        time::{Duration, Instant},
    };

    use sucrose_update::naming::{installer_name, parse_tag, release_text, signature_name};

    use super::*;

    const WAIT: Duration = Duration::from_secs(10);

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

    fn deps(log: &Log, list: Result<Vec<u8>, HttpError>, gate: Option<mpsc::Receiver<()>>) -> UpdateDeps {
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
        }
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
        }
    }

    /// A release list whose newest stable release is `tag`; `with_assets` says whether it holds the files of x64.
    fn list(tag: &str, with_assets: bool) -> Vec<u8> {
        let text = release_text(parse_tag(tag).expect("tag")).expect("text");
        let assets = if with_assets {
            vec![
                serde_json::json!({
                    "name": installer_name(ArchToken::X64, &text, Extension::Executable),
                    "size": 10,
                    "browser_download_url": "https://example.invalid/installer",
                }),
                serde_json::json!({
                    "name": signature_name(ArchToken::X64, &text),
                    "size": 10,
                    "browser_download_url": "https://example.invalid/signature",
                }),
            ]
        } else {
            Vec::new()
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

    /// Every report up to and including the final state of the check.
    fn until_final(receiver: &mpsc::Receiver<UpdateReport>) -> Vec<UpdateReport> {
        let mut seen = Vec::new();
        loop {
            let item = receiver.recv_timeout(WAIT).expect("the check reports in time");
            let last = matches!(&item, UpdateReport::State(view) if view.stage != UpdateStage::Checking);
            seen.push(item);
            if last {
                return seen;
            }
        }
    }

    fn states(reports: &[UpdateReport]) -> Vec<(UpdateStage, Option<UpdateFailure>, Option<String>)> {
        reports
            .iter()
            .filter_map(|item| match item {
                UpdateReport::State(view) => Some((view.stage, view.failure, view.version.clone())),
                UpdateReport::SaveTime(_) => None,
            })
            .collect()
    }

    fn run(snapshot: Snapshot, list: Result<Vec<u8>, HttpError>) -> (Vec<UpdateReport>, Vec<String>) {
        let log: Log = Arc::default();
        let (report, receiver) = collector();
        let mut module = UpdateModule::new();
        assert!(module.start(CheckKind::Manual, snapshot, deps(&log, list, None), report));
        let seen = until_final(&receiver);
        let calls = log.lock().expect("log").clone();
        (seen, calls)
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
        let (seen, _) = run(snapshot(true), Ok(list("v26.12.2.1", true)));

        assert_eq!(
            states(&seen).last().expect("final"),
            &(UpdateStage::Found, None, Some("26.12.2.1".to_owned()))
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
        let log: Log = Arc::default();
        let (report, receiver) = collector();
        let (release, gate) = mpsc::channel();
        let mut module = UpdateModule::new();
        assert!(module.start(
            CheckKind::Manual,
            snapshot(true),
            deps(&log, Ok(list("v26.12.1.1", true)), Some(gate)),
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
            (Arc::clone(&second_log), deps(&second_log, Ok(Vec::new()), None))
        };
        assert!(!module.start(CheckKind::Manual, snapshot(true), second_deps, report));

        assert!(
            second_log.lock().expect("log").is_empty(),
            "the second check did nothing"
        );
        release.send(()).expect("release");
        let seen = until_final(&receiver);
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
        let log: Log = Arc::default();
        let (report, receiver) = collector();
        let mut module = UpdateModule::new();
        for _ in 0..2 {
            assert!(module.start(
                CheckKind::Manual,
                snapshot(true),
                deps(&log, Ok(list("v26.12.1.1", true)), None),
                Arc::clone(&report)
            ));
            until_final(&receiver);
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
                UpdateReport::State(_) => None,
            })
            .collect();
        assert_eq!(times.len(), 1, "one time for one check");
        assert!(!times[0].is_empty());

        // The loop side: no settings file is read or written, so the save is refused and says so without a panic; the pure
        // step that the real host runs stores exactly the reported text.
        let mut host = SettingsHost::unsaved(Settings::default());
        for item in seen {
            if let Some(event) = handle_report(&mut host, item) {
                assert!(matches!(event, PortalEvent::UpdateState(_)));
            }
        }
        let mut settings = Settings::default();
        let before = settings.update.time.clone();
        apply_time(&mut settings, times[0].clone());
        assert_eq!(settings.update.time, times[0]);
        assert_ne!(settings.update.time, before);
    }
}
