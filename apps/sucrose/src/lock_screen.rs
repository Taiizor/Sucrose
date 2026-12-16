//! The lock screen's Apply, the service's side (DESK-10, D-18, D-069, 05-115): the Portal names a theme and choices
//! ([`LockScreenChoice`]); the service resolves the medium file, serves it to the elevated helper over one named pipe and
//! reports every step ([`LockProgressView`], [`LockApplyOutcome`]).
//!
//! An Apply waits for the person at the OS's own prompt, so it runs on a thread of its own, one at a time: a second request while
//! one runs is answered `Busy` and the service loop never waits. The state the Portal shows ([`LockScreenView`]) is the
//! installed state read without elevation ([`sucrose_platform::lock_screen::read_installed`]); the service never sends a path
//! to the Portal or to the helper (the medium travels as bytes, D-069).
//!
//! The elevation call, the medium server and the installed-state reader are injected ([`Deps`]). The service's `run` is the one
//! place that passes the real ones ([`Deps::product`]); every test passes recording fakes, so no test can raise a prompt, open a
//! pipe to a helper or read the real `%ProgramFiles%` state.

use std::{
    fs::File,
    io::Read as _,
    panic::AssertUnwindSafe,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Instant,
};

use sucrose_core::{
    lock_screen::{
        DLL_FILE, Fit, LiveSupport, MAX_MEDIUM_BYTES, MediumHeader, MediumKind, encode_header, live_support,
    },
    theme::{ThemeSource, WallpaperType, check_selected},
    version::app_version,
};
use sucrose_ipc::portal::{
    LiveSupportView, LockApplyOutcome, LockFitView, LockProgressView, LockScreenChoice, LockScreenView, PortalEvent,
};
use sucrose_platform::{
    ELEVATE_EXE, ElevateError, ElevatedVerb, PlatformError,
    lock_screen::{InstalledState, MediumServer, ServeOutcome},
};
use sucrose_update::package::sha256_of;

/// Where the worker's events go (the service sends them to the Portal on its main loop).
pub type Sink = Arc<dyn Fn(PortalEvent) + Send + Sync>;

/// The call that runs a verb in the elevated helper.
pub type Elevate = Arc<dyn Fn(ElevatedVerb) -> Result<(), ElevateError> + Send + Sync>;

/// The call that serves the medium of one Apply to the helper: it returns when the medium is sent or the wait was cancelled, and
/// calls the closure once the helper has connected.
pub type Serve =
    Arc<dyn Fn(&MediumServer, &AtomicBool, &mut dyn FnMut()) -> Result<ServeOutcome, PlatformError> + Send + Sync>;

/// The reader of the installed state.
pub type Installed = Arc<dyn Fn() -> InstalledState + Send + Sync>;

/// What the machine says about live playback, read once.
#[derive(Debug, Clone, Copy)]
pub struct Machine {
    /// `Capabilities::lock_screen_live`.
    pub live: bool,
    /// This Windows build number.
    pub build: u32,
    /// This Windows update build revision.
    pub ubr: u32,
}

/// Everything the worker calls out to.
pub struct Deps {
    /// The elevation call.
    pub elevate: Elevate,
    /// The medium server.
    pub serve: Serve,
    /// The installed-state reader.
    pub installed: Installed,
    /// The Portal's event sink.
    pub sink: Sink,
    /// The elevated helper (the client the server accepts); the App's DLL is the one beside it.
    pub helper: PathBuf,
    /// What the machine says about live playback.
    pub machine: Machine,
}

impl Deps {
    /// The real calls: the OS's elevation prompt, the named-pipe server and the read-only installed state.
    #[must_use]
    pub fn product(sink: Sink) -> Self {
        let helper = std::env::current_exe()
            .map(|running| running.with_file_name(ELEVATE_EXE))
            .unwrap_or_else(|_| PathBuf::from(ELEVATE_EXE));
        let (build, ubr) = sucrose_platform::lock_screen::windows_build_and_ubr();
        let elevate_helper = helper.clone();
        Self {
            elevate: Arc::new(move |verb| sucrose_platform::run_elevated_at(&elevate_helper, verb)),
            serve: Arc::new(sucrose_platform::lock_screen::serve_medium),
            installed: Arc::new(sucrose_platform::lock_screen::read_installed),
            sink,
            helper,
            machine: Machine {
                live: sucrose_platform::current().capabilities().lock_screen_live,
                build,
                ubr,
            },
        }
    }
}

/// The folder key, the file and the kind of the medium an Apply plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// The library folder name of the theme the medium belongs to.
    pub theme: String,
    /// The medium file inside the theme's folder.
    pub file: PathBuf,
    /// The extension of the file, lower case, without the dot.
    pub extension: String,
    /// The kind the extension names.
    pub kind: MediumKind,
}

/// Why no medium could be resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolveError {
    /// The theme is not a playable Video or Gif theme of the library, or its file is missing.
    MediumMissing,
    /// The theme's file is not a medium the lock screen plays, or cannot be framed.
    Unplayable,
}

/// The medium of `choice`: the dialog's theme, which must be one library folder holding a valid Video or Gif theme.
///
/// # Errors
/// [`ResolveError`] when the theme or its file is not usable.
pub fn resolve_medium(library: &Path, _selected: &str, choice: &LockScreenChoice) -> Result<Resolved, ResolveError> {
    let theme = check_selected(
        library,
        &choice.theme,
        &app_version(),
        &[WallpaperType::Video, WallpaperType::Gif],
    )
    .map_err(|_| ResolveError::MediumMissing)?;
    let ThemeSource::File(file) = theme.source else {
        return Err(ResolveError::MediumMissing);
    };
    let extension = file
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let kind = MediumKind::for_extension(&extension).ok_or(ResolveError::Unplayable)?;
    Ok(Resolved {
        theme: choice.theme.clone(),
        file,
        extension,
        kind,
    })
}

/// The header the helper receives for `medium`: its size and SHA-256 (read through the cap, so a file that grows cannot be hashed
/// without end) and the settings of `choice`.
///
/// # Errors
/// [`ResolveError::MediumMissing`] when the file cannot be read, [`ResolveError::Unplayable`] when the header cannot be framed.
pub fn header_of(medium: &Resolved, choice: &LockScreenChoice) -> Result<MediumHeader, ResolveError> {
    let file = File::open(&medium.file).map_err(|_| ResolveError::MediumMissing)?;
    let (size, sha256) = sha256_of(&mut file.take(MAX_MEDIUM_BYTES + 1)).map_err(|_| ResolveError::MediumMissing)?;
    let header = MediumHeader {
        kind: medium.kind,
        extension: medium.extension.clone(),
        size,
        sha256,
        theme: medium.theme.clone(),
        fit: fit_of(choice.fit),
        muted: choice.mute,
        sync: choice.sync,
    };
    encode_header(&header).map_err(|_| ResolveError::Unplayable)?;
    Ok(header)
}

fn fit_of(view: LockFitView) -> Fit {
    match view {
        LockFitView::Cover => Fit::Cover,
        LockFitView::Fill => Fit::Fill,
        LockFitView::Fit => Fit::Fit,
        LockFitView::Center => Fit::Center,
    }
}

fn fit_view(fit: Fit) -> LockFitView {
    match fit {
        Fit::Cover => LockFitView::Cover,
        Fit::Fill => LockFitView::Fill,
        Fit::Fit => LockFitView::Fit,
        Fit::Center => LockFitView::Center,
    }
}

/// What an Apply asks of the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyPlan {
    /// Nothing changes; the answer is `Applied`.
    Nothing,
    /// `lock-remove`: one prompt.
    Remove,
    /// `lock-apply` with this medium: one prompt.
    Apply(MediumHeader),
}

impl ApplyPlan {
    fn name(&self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::Remove => "remove",
            Self::Apply(..) => "apply",
        }
    }
}

/// What the person wants once the theme is known.
#[derive(Debug, Clone, Copy)]
pub enum Want<'a> {
    /// Turn the lock screen off.
    Off,
    /// Play this medium.
    On(&'a MediumHeader),
}

/// The plan for `want` against the installed state.
#[must_use]
pub fn apply_plan(want: Want<'_>, installed: &InstalledState, _app_dll_sha256: Option<&str>) -> ApplyPlan {
    match want {
        Want::Off => {
            if installed.registered {
                ApplyPlan::Remove
            } else {
                ApplyPlan::Nothing
            }
        }
        Want::On(header) => ApplyPlan::Apply(header.clone()),
    }
}

/// The view the Portal shows for `installed` on `machine`; `busy` is whether an Apply runs.
#[must_use]
pub fn view_of(installed: &InstalledState, machine: &Machine, busy: bool) -> LockScreenView {
    let config = installed.config.as_ref();
    let live = match live_support(machine.live, installed.status.as_ref(), machine.build, machine.ubr) {
        LiveSupport::Unsupported => LiveSupportView::Unsupported,
        LiveSupport::Supported => LiveSupportView::Supported,
        LiveSupport::StillImageOnly => LiveSupportView::StillImageOnly,
        LiveSupport::NotChecked => LiveSupportView::NotChecked,
    };
    LockScreenView {
        enabled: installed.registered && config.is_some_and(|config| config.enabled),
        theme: config.map(|config| config.theme.clone()).unwrap_or_default(),
        fit: config.map_or(LockFitView::Cover, |config| fit_view(config.fit)),
        mute: config.is_none_or(|config| config.muted),
        sync: config.is_some_and(|config| config.sync),
        applying: busy,
        live,
        build: machine.build,
        ubr: machine.ubr,
    }
}

/// The App's DLL: the one beside the helper, which `lock-apply` copies into the install folder.
fn app_dll_sha256(helper: &Path) -> Option<String> {
    let mut file = File::open(helper.with_file_name(DLL_FILE)).ok()?;
    sha256_of(&mut file).ok().map(|(_, sha256)| sha256)
}

/// The log name of an outcome.
fn outcome_name(outcome: LockApplyOutcome) -> &'static str {
    match outcome {
        LockApplyOutcome::Applied => "applied",
        LockApplyOutcome::Refused => "refused",
        LockApplyOutcome::Failed => "failed",
        LockApplyOutcome::MediumMissing => "medium_missing",
        LockApplyOutcome::Busy => "busy",
    }
}

/// The worker: one Apply at a time on a thread of its own.
pub struct LockScreenWorker {
    deps: Arc<Deps>,
    busy: Arc<AtomicBool>,
}

impl LockScreenWorker {
    /// A worker that calls out through `deps`.
    #[must_use]
    pub fn new(deps: Deps) -> Self {
        Self {
            deps: Arc::new(deps),
            busy: Arc::new(AtomicBool::new(false)),
        }
    }

    /// The state the Portal shows now (reads the installed state; nothing is changed).
    #[must_use]
    pub fn view(&self) -> LockScreenView {
        view_of(
            &(self.deps.installed)(),
            &self.deps.machine,
            self.busy.load(Ordering::Acquire),
        )
    }

    /// Applies `choice` on a thread of its own and reports through the sink: `Waiting`, `Applying`, the outcome and a fresh view.
    /// `library` is the library folder and `selected` the theme selected on the desktop (`Library.Selected`). A second request
    /// while one runs is answered `Busy` and nothing else.
    pub fn apply(&self, choice: LockScreenChoice, library: PathBuf, selected: String) {
        if self.busy.swap(true, Ordering::AcqRel) {
            tracing::info!("lock screen apply outcome=busy ms=0");
            (self.deps.sink)(PortalEvent::LockScreenApplied(LockApplyOutcome::Busy));
            return;
        }
        let deps = Arc::clone(&self.deps);
        let busy = Arc::clone(&self.busy);
        let started = thread::Builder::new().name("lock-screen".to_owned()).spawn({
            let deps = Arc::clone(&deps);
            let busy = Arc::clone(&busy);
            move || {
                let outcome =
                    std::panic::catch_unwind(AssertUnwindSafe(|| run_apply(&deps, &choice, &library, &selected)))
                        .unwrap_or_else(|_| {
                            tracing::error!("the lock screen apply panicked");
                            LockApplyOutcome::Failed
                        });
                finish(&deps, &busy, outcome);
            }
        });
        if let Err(error) = started {
            tracing::warn!(%error, "lock screen apply failed: the thread cannot start");
            finish(&deps, &busy, LockApplyOutcome::Failed);
        }
    }
}

/// Ends an Apply: the worker is free again before the outcome and the fresh view are sent.
fn finish(deps: &Deps, busy: &AtomicBool, outcome: LockApplyOutcome) {
    busy.store(false, Ordering::Release);
    (deps.sink)(PortalEvent::LockScreenApplied(outcome));
    (deps.sink)(PortalEvent::LockScreen(view_of(
        &(deps.installed)(),
        &deps.machine,
        false,
    )));
}

/// One Apply, from the choice to the outcome; the two log lines 05-122 cuts the measurement by are written here.
fn run_apply(deps: &Deps, choice: &LockScreenChoice, library: &Path, selected: &str) -> LockApplyOutcome {
    let started = Instant::now();
    let end = |outcome: LockApplyOutcome, started: Instant| {
        tracing::info!(
            "lock screen apply outcome={} ms={}",
            outcome_name(outcome),
            started.elapsed().as_millis()
        );
        outcome
    };
    let installed = (deps.installed)();
    let prepared = if choice.enable {
        match resolve_medium(library, selected, choice).and_then(|medium| {
            let header = header_of(&medium, choice)?;
            Ok((medium, header))
        }) {
            Ok(both) => Some(both),
            Err(error) => {
                tracing::info!("lock screen apply theme={} plan=nothing", choice.theme.escape_debug());
                return end(
                    match error {
                        ResolveError::MediumMissing => LockApplyOutcome::MediumMissing,
                        ResolveError::Unplayable => LockApplyOutcome::Failed,
                    },
                    started,
                );
            }
        }
    } else {
        None
    };
    let want = match &prepared {
        Some((_, header)) => Want::On(header),
        None => Want::Off,
    };
    let plan = apply_plan(want, &installed, app_dll_sha256(&deps.helper).as_deref());
    tracing::info!(
        "lock screen apply theme={} plan={}",
        choice.theme.escape_debug(),
        plan.name()
    );
    let outcome = match (&plan, &prepared) {
        (ApplyPlan::Nothing, _) => LockApplyOutcome::Applied,
        (ApplyPlan::Apply(header), Some((medium, _))) => apply_with_medium(deps, &medium.file, header),
        (ApplyPlan::Remove | ApplyPlan::Apply(_), _) => {
            (deps.sink)(PortalEvent::LockScreenProgress(LockProgressView::Waiting));
            outcome_of((deps.elevate)(ElevatedVerb::LockRemove))
        }
    };
    end(outcome, started)
}

fn outcome_of(result: Result<(), ElevateError>) -> LockApplyOutcome {
    match result {
        Ok(()) => LockApplyOutcome::Applied,
        Err(ElevateError::UacRefused) => LockApplyOutcome::Refused,
        Err(error) => {
            tracing::warn!(%error, "lock screen apply failed");
            LockApplyOutcome::Failed
        }
    }
}

/// `lock-apply` with the medium served while the helper runs: the server thread waits for the helper, the elevated call returns
/// when the helper ends, and the server is cancelled and joined after it.
fn apply_with_medium(deps: &Deps, file: &Path, header: &MediumHeader) -> LockApplyOutcome {
    (deps.sink)(PortalEvent::LockScreenProgress(LockProgressView::Waiting));
    let server = MediumServer::for_this_session(file.to_path_buf(), header.clone(), &deps.helper);
    let cancel = Arc::new(AtomicBool::new(false));
    let serving = thread::Builder::new().name("lock-screen-pipe".to_owned()).spawn({
        let serve = Arc::clone(&deps.serve);
        let sink = Arc::clone(&deps.sink);
        let cancel = Arc::clone(&cancel);
        move || {
            let mut connected = || sink(PortalEvent::LockScreenProgress(LockProgressView::Applying));
            serve(&server, &cancel, &mut connected)
        }
    });
    let serving = match serving {
        Ok(serving) => serving,
        Err(error) => {
            tracing::warn!(%error, "lock screen apply failed: the pipe thread cannot start");
            return LockApplyOutcome::Failed;
        }
    };
    // The helper ends the wait: the elevated call returns when it has finished (or the prompt was refused), and only then is the
    // server told to stop waiting for a client that will not come.
    let result = (deps.elevate)(ElevatedVerb::LockApply);
    cancel.store(true, Ordering::Release);
    match serving.join() {
        Ok(Ok(served)) => tracing::debug!(?served, "lock screen medium served"),
        Ok(Err(error)) => tracing::warn!(%error, "lock screen medium not served"),
        Err(_) => tracing::error!("the lock screen pipe thread panicked"),
    }
    outcome_of(result)
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::{Mutex, PoisonError},
        time::Duration,
    };

    use crossbeam_channel::{Receiver, unbounded};

    use super::*;

    /// A per-process scratch library below the target folder, removed when it drops.
    struct Library(PathBuf);

    impl Library {
        fn new(tag: &str) -> Self {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target")
                .join(format!("lock-svc-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).expect("scratch library");
            Self(root)
        }

        /// A theme folder `key` of `kind` (3 Video, 0 Gif) whose Source is `source`; the file holds `bytes` when given.
        fn theme(&self, key: &str, kind: u8, source: &str, bytes: Option<&[u8]>) {
            let dir = self.0.join(key);
            fs::create_dir_all(&dir).expect("theme folder");
            let info = format!(
                r#"{{"AppVersion":"26.10.19.0","Title":"Sample","Type":{kind},"Source":"{source}","License":null}}"#
            );
            fs::write(dir.join("SucroseInfo.json"), info).expect("info");
            if let Some(bytes) = bytes {
                fs::write(dir.join(source), bytes).expect("medium");
            }
        }
    }

    impl Drop for Library {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// What the fakes recorded.
    #[derive(Clone, Default)]
    struct Record {
        asked: Arc<Mutex<Vec<ElevatedVerb>>>,
        served: Arc<Mutex<Vec<MediumHeader>>>,
        installed: Arc<Mutex<InstalledState>>,
    }

    impl Record {
        fn asked(&self) -> Vec<ElevatedVerb> {
            self.asked.lock().unwrap_or_else(PoisonError::into_inner).clone()
        }

        fn served(&self) -> Vec<MediumHeader> {
            self.served.lock().unwrap_or_else(PoisonError::into_inner).clone()
        }
    }

    fn machine() -> Machine {
        Machine {
            live: true,
            build: 26100,
            ubr: 1,
        }
    }

    /// Deps whose elevation answers `answer`, whose server connects at once, and whose events arrive on the returned channel.
    fn deps_with(record: &Record, elevate: Elevate) -> (Deps, Receiver<PortalEvent>) {
        let (sender, events) = unbounded();
        let served = Arc::clone(&record.served);
        let installed = Arc::clone(&record.installed);
        let deps = Deps {
            elevate,
            serve: Arc::new(
                move |server: &MediumServer, _: &AtomicBool, connected: &mut dyn FnMut()| {
                    served
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(server.header.clone());
                    connected();
                    Ok(ServeOutcome::Sent {
                        bytes: server.header.size,
                    })
                },
            ),
            installed: Arc::new(move || installed.lock().unwrap_or_else(PoisonError::into_inner).clone()),
            sink: Arc::new(move |event| {
                let _ = sender.send(event);
            }),
            helper: PathBuf::from("App").join(ELEVATE_EXE),
            machine: machine(),
        };
        (deps, events)
    }

    fn recording_elevate(record: &Record, answer: Result<(), ElevateError>) -> Elevate {
        let asked = Arc::clone(&record.asked);
        Arc::new(move |verb| {
            asked.lock().unwrap_or_else(PoisonError::into_inner).push(verb);
            answer.clone()
        })
    }

    /// Every event up to and including the fresh view that ends an Apply.
    fn until_view(events: &Receiver<PortalEvent>) -> Vec<PortalEvent> {
        let mut seen = Vec::new();
        loop {
            let event = events
                .recv_timeout(Duration::from_secs(20))
                .expect("an event of the apply");
            let last = matches!(event, PortalEvent::LockScreen(..));
            seen.push(event);
            if last {
                return seen;
            }
        }
    }

    fn choice(theme: &str) -> LockScreenChoice {
        LockScreenChoice {
            theme: theme.to_owned(),
            enable: true,
            fit: LockFitView::Fill,
            mute: true,
            sync: false,
        }
    }

    #[test]
    fn apply_of_a_video_theme_serves_its_file_and_runs_lock_apply_once() {
        let library = Library::new("tracer");
        library.theme("Theme One", 3, "video.mp4", Some(b"not really a video"));
        let record = Record::default();
        let (deps, events) = deps_with(&record, recording_elevate(&record, Ok(())));
        let worker = LockScreenWorker::new(deps);

        worker.apply(choice("Theme One"), library.0.clone(), String::new());
        let seen = until_view(&events);

        assert_eq!(record.asked(), vec![ElevatedVerb::LockApply], "one prompt");
        let served = record.served();
        assert_eq!(served.len(), 1);
        assert_eq!(served[0].theme, "Theme One");
        assert_eq!(served[0].extension, "mp4");
        assert_eq!(served[0].size, 18);
        assert_eq!(served[0].fit, Fit::Fill);
        assert!(served[0].muted);
        assert!(
            matches!(
                seen.as_slice(),
                [
                    PortalEvent::LockScreenProgress(LockProgressView::Waiting),
                    PortalEvent::LockScreenProgress(LockProgressView::Applying),
                    PortalEvent::LockScreenApplied(LockApplyOutcome::Applied),
                    PortalEvent::LockScreen(view),
                ] if !view.applying
            ),
            "{seen:?}"
        );
    }
}
