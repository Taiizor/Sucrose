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

use sucrose_config::model::Settings;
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

use crate::os_wallpaper::single_name;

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

/// The medium of the theme `key`: a valid Video or Gif theme of the library whose file is a medium the lock screen plays, is not
/// empty and is not over the cap (the length is read from the file system, never by reading the file).
fn playable(library: &Path, key: &str) -> Result<Resolved, ResolveError> {
    let theme = check_selected(
        library,
        key,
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
    let length = std::fs::metadata(&file).map_err(|_| ResolveError::MediumMissing)?.len();
    if length == 0 {
        return Err(ResolveError::MediumMissing);
    }
    check_size(length)?;
    Ok(Resolved {
        theme: key.to_owned(),
        file,
        extension,
        kind,
    })
}

/// The theme whose medium an Apply of `choice` plays: with Sync on, the Video or Gif theme the desktop has selected (`selected`,
/// `Library.Selected`) when it is usable, otherwise the dialog's theme (D-18: Sync updates the copy only on Apply). Every key must
/// be one library folder name, or nothing of the library is touched.
fn target_key<'a>(library: &Path, selected: &'a str, choice: &'a LockScreenChoice) -> Result<&'a str, ResolveError> {
    if !single_name(&choice.theme) {
        return Err(ResolveError::MediumMissing);
    }
    if choice.sync && single_name(selected) && playable(library, selected).is_ok() {
        return Ok(selected);
    }
    Ok(&choice.theme)
}

/// The medium of `choice` (see [`target_key`] for which theme).
///
/// # Errors
/// [`ResolveError`] when the theme or its file is not usable.
pub fn resolve_medium(library: &Path, selected: &str, choice: &LockScreenChoice) -> Result<Resolved, ResolveError> {
    playable(library, target_key(library, selected, choice)?)
}

/// Refuses a medium size the helper would refuse: the cap is [`MAX_MEDIUM_BYTES`].
///
/// # Errors
/// [`ResolveError::Unplayable`] when `size` is above the cap.
pub fn check_size(size: u64) -> Result<(), ResolveError> {
    if size > MAX_MEDIUM_BYTES {
        Err(ResolveError::Unplayable)
    } else {
        Ok(())
    }
}

/// The header the helper receives for `medium`: its size and SHA-256 (read through the cap, so a file that grows cannot be hashed
/// without end) and the settings of `choice`.
///
/// # Errors
/// [`ResolveError::MediumMissing`] when the file cannot be read, [`ResolveError::Unplayable`] when the header cannot be framed.
pub fn header_of(medium: &Resolved, choice: &LockScreenChoice) -> Result<MediumHeader, ResolveError> {
    let file = File::open(&medium.file).map_err(|_| ResolveError::MediumMissing)?;
    let (size, sha256) = sha256_of(&mut file.take(MAX_MEDIUM_BYTES + 1)).map_err(|_| ResolveError::MediumMissing)?;
    check_size(size)?;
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

/// The theme Sync with Desktop follows: `Library.Selected`, the theme of the last Use. In Per display mode too: the legacy app had no
/// Per display mode, and its `SyncLockScreen` read `Library.Selected`, never a monitor's own assignment, so one lock screen
/// follows one theme.
#[must_use]
pub fn sync_theme(settings: &Settings) -> String {
    settings.library.selected.clone()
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
    /// Turn the lock screen off for the theme `theme` (a lock screen that plays another theme is left alone).
    Off {
        /// The theme key.
        theme: &'a str,
    },
    /// Play this medium.
    On(&'a MediumHeader),
}

/// Whether the installed lock screen is already what `header` asks for: registered and on, the same theme, medium (SHA-256), fit,
/// sound and Sync, and the same DLL as the App's (a new App brings a new DLL, which an Apply installs).
fn is_current(header: &MediumHeader, installed: &InstalledState, app_dll_sha256: Option<&str>) -> bool {
    installed.registered
        && installed.config.as_ref().is_some_and(|config| {
            config.enabled
                && config.theme == header.theme
                && config.sha256 == header.sha256
                && config.fit == header.fit
                && config.muted == header.muted
                && config.sync == header.sync
        })
        && app_dll_sha256.is_some()
        && installed.dll_sha256.as_deref() == app_dll_sha256
}

/// The plan for `want` against the installed state: an Apply that changes nothing asks for nothing, Off removes only the theme
/// that is the current medium, and anything else is one elevated Apply.
#[must_use]
pub fn apply_plan(want: Want<'_>, installed: &InstalledState, app_dll_sha256: Option<&str>) -> ApplyPlan {
    match want {
        Want::Off { theme } => {
            let current = installed.config.as_ref().is_some_and(|config| config.theme == theme);
            if installed.registered && current {
                ApplyPlan::Remove
            } else {
                ApplyPlan::Nothing
            }
        }
        Want::On(header) if is_current(header, installed, app_dll_sha256) => ApplyPlan::Nothing,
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
    let refused = |error: ResolveError| {
        tracing::info!("lock screen apply theme={} plan=nothing", choice.theme.escape_debug());
        end(
            match error {
                ResolveError::MediumMissing => LockApplyOutcome::MediumMissing,
                ResolveError::Unplayable => LockApplyOutcome::Failed,
            },
            started,
        )
    };
    let (theme, prepared) = if choice.enable {
        match resolve_medium(library, selected, choice).and_then(|medium| {
            let header = header_of(&medium, choice)?;
            Ok((medium, header))
        }) {
            Ok((medium, header)) => (medium.theme.clone(), Some((medium, header))),
            Err(error) => return refused(error),
        }
    } else {
        match target_key(library, selected, choice) {
            Ok(theme) => (theme.to_owned(), None),
            Err(error) => return refused(error),
        }
    };
    let want = match &prepared {
        Some((_, header)) => Want::On(header),
        None => Want::Off { theme: &theme },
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

    use crossbeam_channel::{Receiver, bounded, unbounded};
    use sucrose_config::model::DisplayAssignment;
    use sucrose_core::lock_screen::{CONFIG_VERSION, Elements, LockConfig, LockStatus};

    use super::*;

    /// A per-process scratch folder below the target folder, removed when it drops: `Library` holds the themes, `App` stands for the
    /// folder of the helper and the App's DLL.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target")
                .join(format!("lock-svc-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("Library")).expect("scratch library");
            fs::create_dir_all(root.join("App")).expect("scratch app folder");
            Self(root)
        }

        fn library(&self) -> PathBuf {
            self.0.join("Library")
        }

        fn helper(&self) -> PathBuf {
            self.0.join("App").join(ELEVATE_EXE)
        }

        /// A theme folder `key` of `kind` (3 Video, 0 Gif, 2 Web) whose Source is `source`; the file holds `bytes` when given.
        fn theme(&self, key: &str, kind: u8, source: &str, bytes: Option<&[u8]>) {
            let dir = self.library().join(key);
            fs::create_dir_all(&dir).expect("theme folder");
            let info = format!(
                r#"{{"AppVersion":"26.10.19.0","Title":"Sample","Type":{kind},"Source":"{source}","License":null}}"#
            );
            fs::write(dir.join("SucroseInfo.json"), info).expect("info");
            if let Some(bytes) = bytes {
                fs::write(dir.join(source), bytes).expect("medium");
            }
        }

        /// The App's DLL beside the helper, holding `bytes`.
        fn app_dll(&self, bytes: &[u8]) -> String {
            fs::write(self.helper().with_file_name(DLL_FILE), bytes).expect("dll");
            hex_of(bytes)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn hex_of(bytes: &[u8]) -> String {
        sha256_of(&mut std::io::Cursor::new(bytes.to_vec())).expect("hash").1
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

        fn install(&self, state: InstalledState) {
            *self.installed.lock().unwrap_or_else(PoisonError::into_inner) = state;
        }
    }

    fn machine() -> Machine {
        Machine {
            live: true,
            build: 26100,
            ubr: 1,
        }
    }

    /// Deps whose elevation is `elevate`, whose server connects at once, and whose events arrive on the returned channel.
    fn deps_with(record: &Record, helper: PathBuf, elevate: Elevate) -> (Deps, Receiver<PortalEvent>) {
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
            helper,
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

    /// The outcome of an Apply: the one `LockScreenApplied` among `seen`.
    fn outcome(seen: &[PortalEvent]) -> LockApplyOutcome {
        seen.iter()
            .find_map(|event| match event {
                PortalEvent::LockScreenApplied(outcome) => Some(*outcome),
                _ => None,
            })
            .expect("an outcome")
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

    /// Runs one Apply against fakes that answer `answer` and returns what they recorded with the events.
    fn run_one(
        scratch: &Scratch,
        record: &Record,
        answer: Result<(), ElevateError>,
        choice: LockScreenChoice,
        selected: &str,
    ) -> Vec<PortalEvent> {
        let (deps, events) = deps_with(record, scratch.helper(), recording_elevate(record, answer));
        LockScreenWorker::new(deps).apply(choice, scratch.library(), selected.to_owned());
        until_view(&events)
    }

    #[test]
    fn apply_of_a_video_theme_serves_its_file_and_runs_lock_apply_once() {
        let scratch = Scratch::new("tracer");
        scratch.theme("Theme One", 3, "video.mp4", Some(b"not really a video"));
        let record = Record::default();

        let seen = run_one(&scratch, &record, Ok(()), choice("Theme One"), "");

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

    #[test]
    fn sync_on_takes_the_video_or_gif_theme_selected_on_the_desktop() {
        let scratch = Scratch::new("sync-video");
        scratch.theme("Card", 3, "card.mp4", Some(b"card video"));
        scratch.theme("Desktop Video", 3, "desktop.mp4", Some(b"desktop video"));
        scratch.theme("Desktop Gif", 0, "desktop.gif", Some(b"GIF89a desktop"));
        for (selected, extension) in [("Desktop Video", "mp4"), ("Desktop Gif", "gif")] {
            let record = Record::default();
            let mut sync = choice("Card");
            sync.sync = true;

            let seen = run_one(&scratch, &record, Ok(()), sync, selected);

            assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
            let served = record.served();
            assert_eq!(served.len(), 1, "{selected}");
            assert_eq!(served[0].theme, selected, "whatever card opened the dialog");
            assert_eq!(served[0].extension, extension);
            assert!(served[0].sync, "the copy remembers that it follows the desktop");
        }
    }

    #[test]
    fn sync_on_with_another_type_selected_takes_the_dialog_theme() {
        let scratch = Scratch::new("sync-web");
        scratch.theme("Card", 3, "card.mp4", Some(b"card video"));
        scratch.theme("Desktop Web", 2, "index.html", Some(b"<html></html>"));
        for selected in ["Desktop Web", "No Such Theme", ""] {
            let record = Record::default();
            let mut sync = choice("Card");
            sync.sync = true;

            let seen = run_one(&scratch, &record, Ok(()), sync, selected);

            assert_eq!(outcome(&seen), LockApplyOutcome::Applied, "{selected:?}");
            assert_eq!(record.served()[0].theme, "Card", "{selected:?}");
        }
    }

    #[test]
    fn sync_in_per_display_mode_reads_library_selected_and_not_the_assignments() {
        let scratch = Scratch::new("sync-per-display");
        scratch.theme("Card", 3, "card.mp4", Some(b"card video"));
        scratch.theme("Last Used", 3, "last.mp4", Some(b"last used video"));
        scratch.theme("Monitor One", 3, "one.mp4", Some(b"monitor one video"));
        scratch.theme("Monitor Two", 3, "two.mp4", Some(b"monitor two video"));
        let mut settings = Settings::default();
        settings.library.selected = "Last Used".to_owned();
        settings.engine.display_assignments = Some(
            ["Monitor One", "Monitor Two"]
                .into_iter()
                .enumerate()
                .map(|(index, theme)| DisplayAssignment {
                    monitor_id: format!("monitor-{index}"),
                    device_name: format!("display-{index}"),
                    theme: theme.to_owned(),
                })
                .collect(),
        );
        let record = Record::default();
        let mut sync = choice("Card");
        sync.sync = true;

        let seen = run_one(&scratch, &record, Ok(()), sync, &sync_theme(&settings));

        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        assert_eq!(
            record.served()[0].theme,
            "Last Used",
            "one lock screen follows the theme of the last Use"
        );
    }

    #[test]
    fn an_unchanged_apply_makes_no_elevated_call() {
        let scratch = Scratch::new("unchanged");
        let bytes = b"the same medium";
        scratch.theme("Theme One", 3, "video.mp4", Some(bytes));
        let dll = scratch.app_dll(b"the app dll");
        let config = LockConfig {
            version: CONFIG_VERSION,
            enabled: true,
            kind: MediumKind::Video,
            medium: Some("Medium.mp4".to_owned()),
            fit: Fit::Fill,
            muted: true,
            theme: "Theme One".to_owned(),
            extension: "mp4".to_owned(),
            size: bytes.len() as u64,
            sha256: hex_of(bytes),
            sync: false,
            written: String::new(),
        };
        let same = InstalledState {
            registered: true,
            config: Some(config.clone()),
            status: None,
            dll_sha256: Some(dll.clone()),
        };

        let record = Record::default();
        record.install(same.clone());
        let seen = run_one(&scratch, &record, Ok(()), choice("Theme One"), "");
        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        assert!(record.asked().is_empty(), "nothing to change, no prompt");
        assert!(record.served().is_empty());

        // Any one difference asks again: another fit, another sound setting, another DLL, no registration.
        let mut changed = Vec::new();
        changed.push(InstalledState {
            config: Some(LockConfig {
                fit: Fit::Cover,
                ..config.clone()
            }),
            ..same.clone()
        });
        changed.push(InstalledState {
            config: Some(LockConfig {
                muted: false,
                ..config.clone()
            }),
            ..same.clone()
        });
        changed.push(InstalledState {
            config: Some(LockConfig {
                sync: true,
                ..config.clone()
            }),
            ..same.clone()
        });
        changed.push(InstalledState {
            dll_sha256: Some("0".repeat(64)),
            ..same.clone()
        });
        changed.push(InstalledState {
            registered: false,
            ..same
        });
        for state in changed {
            let record = Record::default();
            record.install(state);
            let seen = run_one(&scratch, &record, Ok(()), choice("Theme One"), "");
            assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
            assert_eq!(record.asked(), vec![ElevatedVerb::LockApply]);
        }
    }

    #[test]
    fn a_missing_empty_or_unnamed_medium_is_medium_missing() {
        let scratch = Scratch::new("missing");
        scratch.theme("Unnamed", 3, "", None);
        scratch.theme("Missing", 3, "gone.mp4", None);
        scratch.theme("Empty", 3, "empty.mp4", Some(b""));
        for theme in ["Unnamed", "Missing", "Empty"] {
            let record = Record::default();

            let seen = run_one(&scratch, &record, Ok(()), choice(theme), "");

            assert_eq!(outcome(&seen), LockApplyOutcome::MediumMissing, "{theme}");
            assert!(record.asked().is_empty(), "{theme}: no prompt");
            assert!(record.served().is_empty(), "{theme}: nothing served");
            assert!(
                !seen
                    .iter()
                    .any(|event| matches!(event, PortalEvent::LockScreenProgress(..))),
                "{theme}: nothing was waited for"
            );
        }
    }

    #[test]
    fn a_medium_one_byte_over_the_cap_fails_before_any_prompt() {
        assert_eq!(check_size(MAX_MEDIUM_BYTES), Ok(()), "exactly the cap is served");
        assert_eq!(check_size(MAX_MEDIUM_BYTES + 1), Err(ResolveError::Unplayable));

        let scratch = Scratch::new("over-cap");
        scratch.theme("Huge", 3, "huge.mp4", Some(b""));
        let file = scratch.library().join("Huge").join("huge.mp4");
        // A file that only claims the size: the cap is checked from its length, before a byte is read.
        fs::OpenOptions::new()
            .write(true)
            .open(&file)
            .expect("open")
            .set_len(MAX_MEDIUM_BYTES + 1)
            .expect("set length");
        let record = Record::default();
        let started = Instant::now();

        let seen = run_one(&scratch, &record, Ok(()), choice("Huge"), "");

        assert_eq!(outcome(&seen), LockApplyOutcome::Failed);
        assert!(
            record.asked().is_empty() && record.served().is_empty(),
            "no prompt, no pipe"
        );
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "refused from the length, not after hashing 2 GiB"
        );
    }

    #[test]
    fn enable_off_on_the_current_medium_runs_lock_remove_and_on_another_theme_does_nothing() {
        let scratch = Scratch::new("off");
        scratch.theme("Playing", 3, "playing.mp4", Some(b"playing"));
        scratch.theme("Other", 3, "other.mp4", Some(b"other"));
        let on = InstalledState {
            registered: true,
            config: Some(LockConfig {
                enabled: true,
                theme: "Playing".to_owned(),
                ..LockConfig::default()
            }),
            status: None,
            dll_sha256: None,
        };
        let off = |theme: &str| LockScreenChoice {
            enable: false,
            ..choice(theme)
        };

        let record = Record::default();
        record.install(on.clone());
        let seen = run_one(&scratch, &record, Ok(()), off("Playing"), "");
        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        assert_eq!(record.asked(), vec![ElevatedVerb::LockRemove], "one prompt");
        assert!(record.served().is_empty(), "no medium for a remove");

        let record = Record::default();
        record.install(on.clone());
        let seen = run_one(&scratch, &record, Ok(()), off("Other"), "");
        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        assert!(record.asked().is_empty(), "another theme: nothing changes");

        let record = Record::default();
        let seen = run_one(&scratch, &record, Ok(()), off("Playing"), "");
        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        assert!(record.asked().is_empty(), "nothing installed: nothing to remove");

        // With Sync on, the theme that counts is the one the desktop selected.
        let record = Record::default();
        record.install(on);
        let mut synced = off("Other");
        synced.sync = true;
        let seen = run_one(&scratch, &record, Ok(()), synced, "Playing");
        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        assert_eq!(record.asked(), vec![ElevatedVerb::LockRemove]);
    }

    #[test]
    fn a_refused_prompt_is_refused_and_a_failed_helper_is_failed() {
        let scratch = Scratch::new("answers");
        scratch.theme("Theme One", 3, "video.mp4", Some(b"a video"));
        for (answer, expected) in [
            (Err(ElevateError::UacRefused), LockApplyOutcome::Refused),
            (
                Err(ElevateError::Failed("the helper failed".to_owned())),
                LockApplyOutcome::Failed,
            ),
        ] {
            let record = Record::default();
            let seen = run_one(&scratch, &record, answer, choice("Theme One"), "");
            assert_eq!(outcome(&seen), expected);
            assert_eq!(record.asked(), vec![ElevatedVerb::LockApply]);
        }
    }

    #[test]
    fn a_second_apply_while_one_runs_is_busy() {
        let scratch = Scratch::new("busy");
        scratch.theme("Theme One", 3, "video.mp4", Some(b"a video"));
        let record = Record::default();
        let (entered_sender, entered) = bounded::<()>(1);
        let (release, released) = bounded::<()>(1);
        let asked = Arc::clone(&record.asked);
        let elevate: Elevate = Arc::new(move |verb| {
            asked.lock().unwrap_or_else(PoisonError::into_inner).push(verb);
            let _ = entered_sender.send(());
            let _ = released.recv_timeout(Duration::from_secs(20));
            Ok(())
        });
        let (deps, events) = deps_with(&record, scratch.helper(), elevate);
        let worker = LockScreenWorker::new(deps);

        worker.apply(choice("Theme One"), scratch.library(), String::new());
        entered
            .recv_timeout(Duration::from_secs(20))
            .expect("the first apply reached the prompt");
        assert!(worker.view().applying, "the view says an Apply runs");
        worker.apply(choice("Theme One"), scratch.library(), String::new());
        let busy = loop {
            match events.recv_timeout(Duration::from_secs(20)).expect("an event") {
                PortalEvent::LockScreenProgress(..) => {}
                other => break other,
            }
        };
        assert_eq!(busy, PortalEvent::LockScreenApplied(LockApplyOutcome::Busy));

        release.send(()).expect("release the first apply");
        let seen = until_view(&events);
        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        assert_eq!(
            record.asked(),
            vec![ElevatedVerb::LockApply],
            "the second request asked for nothing"
        );
        assert!(!worker.view().applying);
    }

    #[test]
    fn a_theme_key_that_is_not_one_folder_name_is_refused() {
        let scratch = Scratch::new("keys");
        scratch.theme("Theme One", 3, "video.mp4", Some(b"a video"));
        // A video outside the library that a key with a separator would reach.
        fs::create_dir_all(scratch.0.join("Outside")).expect("outside");
        fs::write(
            scratch.0.join("Outside").join("SucroseInfo.json"),
            r#"{"AppVersion":"26.10.19.0","Title":"Outside","Type":3,"Source":"video.mp4","License":null}"#,
        )
        .expect("info");
        fs::write(scratch.0.join("Outside").join("video.mp4"), b"outside video").expect("medium");
        for key in [
            "../Outside",
            "Theme One/..",
            "Theme One\\..\\Outside",
            "C:\\Windows",
            ".",
            "..",
            "",
            "/Outside",
        ] {
            let record = Record::default();
            let seen = run_one(&scratch, &record, Ok(()), choice(key), "");
            assert_eq!(outcome(&seen), LockApplyOutcome::MediumMissing, "{key:?}");
            assert!(record.asked().is_empty() && record.served().is_empty(), "{key:?}");
        }
        // A synced key is checked too: the desktop's selection cannot leave the library either.
        let record = Record::default();
        let mut sync = choice("Theme One");
        sync.sync = true;
        let seen = run_one(&scratch, &record, Ok(()), sync, "../Outside");
        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        assert_eq!(
            record.served()[0].theme,
            "Theme One",
            "an unusable selection is passed over"
        );
    }

    #[test]
    fn the_view_names_the_theme_and_the_live_support_from_the_installed_state() {
        let on = |status: Option<LockStatus>| InstalledState {
            registered: true,
            config: Some(LockConfig {
                enabled: true,
                theme: "Theme One".to_owned(),
                fit: Fit::Center,
                muted: false,
                sync: true,
                ..LockConfig::default()
            }),
            status,
            dll_sha256: None,
        };
        let status = |elements, ubr| LockStatus {
            build: 26100,
            ubr,
            elements: Some(elements),
            ..LockStatus::default()
        };

        let view = view_of(&on(None), &machine(), false);
        assert!(view.enabled && view.sync && !view.mute && !view.applying);
        assert_eq!(view.theme, "Theme One");
        assert_eq!(view.fit, LockFitView::Center);
        assert_eq!((view.build, view.ubr), (26100, 1));
        assert_eq!(view.live, LiveSupportView::Supported, "26100 is a verified build");

        let found = view_of(&on(Some(status(Elements::Found, 9))), &machine(), true);
        assert_eq!(found.live, LiveSupportView::Supported, "found on this build");
        assert!(found.applying);
        let not_found = view_of(&on(Some(status(Elements::NotFound, 1))), &machine(), false);
        assert_eq!(
            not_found.live,
            LiveSupportView::StillImageOnly,
            "not found on this build and revision"
        );
        let unverified = Machine {
            build: 27000,
            ..machine()
        };
        assert_eq!(view_of(&on(None), &unverified, false).live, LiveSupportView::NotChecked);
        let no_route = Machine {
            live: false,
            ..machine()
        };
        assert_eq!(view_of(&on(None), &no_route, false).live, LiveSupportView::Unsupported);

        let off = view_of(&InstalledState::default(), &machine(), false);
        assert!(
            !off.enabled && off.mute && !off.sync && off.theme.is_empty(),
            "no Config.json: the feature is off"
        );
        let unregistered = InstalledState {
            registered: false,
            ..on(None)
        };
        assert!(
            !view_of(&unregistered, &machine(), false).enabled,
            "keys gone: off, whatever the config says"
        );
    }
}
