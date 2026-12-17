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
    LiveSupportView, LockApplyOutcome, LockFitView, LockModeView, LockProgressView, LockScreenChoice, LockScreenView,
    PortalEvent,
};
use sucrose_platform::{
    ELEVATE_EXE, ElevateError, ElevatedVerb, PlatformError,
    lock_picture::{CurrentPicture, PictureSource},
    lock_screen::{InstalledState, MediumServer, ServeOutcome},
};
use sucrose_update::package::sha256_of;

use crate::{
    lock_picture::{PictureFiles, PictureState, previous_extension, render_still},
    os_wallpaper::{single_name, thumbnail_file, wallpaper_file},
};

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

/// The size in pixels of the primary monitor (the canvas of a still picture), or `None` when the OS reports no monitor.
pub type Screen = Arc<dyn Fn() -> Option<(u32, u32)> + Send + Sync>;

/// The calls that read and set the account's lock screen picture (the still-image fallback, D-16). The service's `run` is the one
/// place that passes the real ones ([`Deps::product`]); every test passes an in-memory fake, so no test reads or sets the
/// person's real picture.
pub trait PictureOs: Send + Sync {
    /// The picture on the lock screen now; `Ok(None)` when neither reader of the OS gave one.
    ///
    /// # Errors
    /// When the OS call could not be made.
    fn read_current(&self) -> Result<Option<CurrentPicture>, PlatformError>;

    /// Sets the lock screen picture to the file `path`.
    ///
    /// # Errors
    /// When the OS refused the file or the call.
    fn set_picture(&self, path: &Path) -> Result<(), PlatformError>;
}

/// The real picture calls of the OS.
struct SystemPicture;

impl PictureOs for SystemPicture {
    fn read_current(&self) -> Result<Option<CurrentPicture>, PlatformError> {
        sucrose_platform::lock_picture::read_current()
    }

    fn set_picture(&self, path: &Path) -> Result<(), PlatformError> {
        sucrose_platform::lock_picture::set_picture(path)
    }
}

/// The size of the primary monitor (the first one when none is marked primary).
fn primary_screen() -> Option<(u32, u32)> {
    let monitors = sucrose_platform::current().monitors();
    let monitor = monitors
        .iter()
        .find(|monitor| monitor.primary)
        .or_else(|| monitors.first())?;
    Some((
        u32::try_from(monitor.rect.width()).ok()?,
        u32::try_from(monitor.rect.height()).ok()?,
    ))
}

/// What the machine says about live playback, read once.
#[derive(Debug, Clone, Copy)]
pub struct Machine {
    /// `Capabilities::lock_screen_live`.
    pub live: bool,
    /// This Windows build number.
    pub build: u32,
    /// This Windows update build revision.
    pub ubr: u32,
    /// `Capabilities::lock_screen_picture`.
    pub picture: bool,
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
    /// What the machine says about live playback and the still picture.
    pub machine: Machine,
    /// The account's lock screen picture calls.
    pub pictures: Arc<dyn PictureOs>,
    /// The primary monitor's size.
    pub screen: Screen,
    /// The data folder, where the picture mode keeps its files; `None` when the OS reports none (no still picture then).
    pub data: Option<PathBuf>,
}

impl Deps {
    /// The real calls: the OS's elevation prompt, the named-pipe server, the read-only installed state and the lock screen picture
    /// of the account. `data` is the data folder.
    #[must_use]
    pub fn product(sink: Sink, data: Option<PathBuf>) -> Self {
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
                picture: sucrose_platform::current().capabilities().lock_screen_picture,
            },
            pictures: Arc::new(SystemPicture),
            screen: Arc::new(primary_screen),
            data,
        }
    }

    /// The picture mode's files, when there is a data folder.
    fn files(&self) -> Option<PictureFiles> {
        self.data.as_deref().map(PictureFiles::new)
    }

    /// The view the Portal shows now (reads the installed state and the picture mode's files; nothing is changed).
    fn view(&self, busy: bool) -> LockScreenView {
        let snapshot = self
            .files()
            .map_or_else(PictureSnapshot::default, |files| PictureSnapshot {
                state: files.state(),
                previous_kept: files.previous().is_some(),
            });
        view_of(&(self.installed)(), &self.machine, busy, &snapshot)
    }
}

/// What the picture mode's files say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PictureSnapshot {
    /// The still picture that is set, if any.
    pub state: Option<PictureState>,
    /// Whether the person's own picture is held.
    pub previous_kept: bool,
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

/// The theme an Off removes. The lock screen that is installed plays `installed` (the theme of the provider's config or of the picture
/// state); the dialog is opened from the card of that theme, but the desktop may have moved on to another one, which a Sync would
/// name in [`target_key`]. Off must not depend on the desktop theme (WR-07): the dialog's own theme counts as well as the synced
/// one, so the installed one is removed when it equals either.
fn off_target<'a>(
    library: &Path,
    selected: &'a str,
    choice: &'a LockScreenChoice,
    installed: Option<&str>,
) -> Result<&'a str, ResolveError> {
    let target = target_key(library, selected, choice)?;
    Ok(if installed == Some(choice.theme.as_str()) {
        &choice.theme
    } else {
        target
    })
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
    /// The still-image fallback: the theme's thumbnail drawn with the Fit and set as the account's lock screen picture (no
    /// prompt of its own; a provider that is still registered is removed first, with one prompt).
    Picture,
    /// Off in the picture mode: the person's own picture is set back when it is held, and the picture mode is forgotten.
    Restore,
}

impl ApplyPlan {
    fn name(&self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::Remove => "remove",
            Self::Apply(..) => "apply",
            Self::Picture => "picture",
            Self::Restore => "restore",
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

/// What the machine offers on this build: live playback where the DLL can play (or has not been checked), the still picture where it
/// cannot (live playback is not possible on this build or at all, and the OS has a lock screen picture), nothing where neither is
/// there. Both capabilities false is `Unsupported`, never faked (D-002).
#[must_use]
pub fn support_of(installed: &InstalledState, machine: &Machine) -> LiveSupportView {
    match (
        live_support(machine.live, installed.status.as_ref(), machine.build, machine.ubr),
        machine.picture,
    ) {
        (LiveSupport::Supported, _) => LiveSupportView::Supported,
        (LiveSupport::NotChecked, _) => LiveSupportView::NotChecked,
        (LiveSupport::StillImageOnly | LiveSupport::Unsupported, true) => LiveSupportView::StillImageOnly,
        (LiveSupport::StillImageOnly | LiveSupport::Unsupported, false) => LiveSupportView::Unsupported,
    }
}

/// The view the Portal shows for `installed` on `machine` with the picture mode's files `picture`; `busy` is whether an Apply runs.
/// The mode is Live while the provider is registered and enabled, else Picture while a still picture is set, else Off.
#[must_use]
pub fn view_of(installed: &InstalledState, machine: &Machine, busy: bool, picture: &PictureSnapshot) -> LockScreenView {
    let config = installed.config.as_ref();
    let live_on = installed.registered && config.is_some_and(|config| config.enabled);
    let (mode, state) = match (&picture.state, live_on) {
        (_, true) => (LockModeView::Live, None),
        (Some(state), false) => (LockModeView::Picture, Some(state)),
        (None, false) => (LockModeView::Off, None),
    };
    LockScreenView {
        enabled: mode != LockModeView::Off,
        theme: state
            .map(|state| state.theme.clone())
            .or_else(|| config.map(|config| config.theme.clone()))
            .unwrap_or_default(),
        fit: state.map_or_else(
            || config.map_or(LockFitView::Cover, |config| fit_view(config.fit)),
            |state| state.fit,
        ),
        mute: state.is_some() || config.is_none_or(|config| config.muted),
        sync: state.map_or_else(|| config.is_some_and(|config| config.sync), |state| state.sync),
        applying: busy,
        live: support_of(installed, machine),
        build: machine.build,
        ubr: machine.ubr,
        mode,
        previous_picture_kept: picture.previous_kept,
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
        self.deps.view(self.busy.load(Ordering::Acquire))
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
    (deps.sink)(PortalEvent::LockScreen(deps.view(false)));
}

/// The log line that ends an Apply (05-122 cuts the measurement by it).
fn end(outcome: LockApplyOutcome, started: Instant) -> LockApplyOutcome {
    tracing::info!(
        "lock screen apply outcome={} ms={}",
        outcome_name(outcome),
        started.elapsed().as_millis()
    );
    outcome
}

/// The end of an Apply whose theme or medium could not be resolved: nothing changed.
fn refused(choice: &LockScreenChoice, error: ResolveError, started: Instant) -> LockApplyOutcome {
    tracing::info!("lock screen apply theme={} plan=nothing", choice.theme.escape_debug());
    end(
        match error {
            ResolveError::MediumMissing => LockApplyOutcome::MediumMissing,
            ResolveError::Unplayable => LockApplyOutcome::Failed,
        },
        started,
    )
}

/// One Apply, from the choice to the outcome; the two log lines 05-122 cuts the measurement by are written here.
fn run_apply(deps: &Deps, choice: &LockScreenChoice, library: &Path, selected: &str) -> LockApplyOutcome {
    let started = Instant::now();
    let installed = (deps.installed)();
    let support = support_of(&installed, &deps.machine);
    if support == LiveSupportView::Unsupported {
        tracing::info!(
            "lock screen apply theme={} plan=nothing: this OS offers neither live playback nor a lock screen picture",
            choice.theme.escape_debug()
        );
        return end(LockApplyOutcome::Failed, started);
    }
    if choice.enable && support == LiveSupportView::StillImageOnly {
        return run_picture(deps, choice, library, selected, &installed, started);
    }
    if !choice.enable
        && let Some(files) = deps.files()
        && let Some(state) = files.state()
        && off_target(library, selected, choice, Some(&state.theme)).is_ok_and(|theme| theme == state.theme)
    {
        return run_restore(deps, &files, &state, started);
    }
    let (theme, prepared) = if choice.enable {
        match resolve_medium(library, selected, choice).and_then(|medium| {
            let header = header_of(&medium, choice)?;
            Ok((medium, header))
        }) {
            Ok((medium, header)) => (medium.theme.clone(), Some((medium, header))),
            Err(error) => return refused(choice, error, started),
        }
    } else {
        let installed_theme = installed.config.as_ref().map(|config| config.theme.as_str());
        match off_target(library, selected, choice, installed_theme) {
            Ok(theme) => (theme.to_owned(), None),
            Err(error) => return refused(choice, error, started),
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
        // The picture plans are made and run by `run_picture` and `run_restore`, never here.
        (ApplyPlan::Picture | ApplyPlan::Restore, _) => LockApplyOutcome::Failed,
        (ApplyPlan::Remove | ApplyPlan::Apply(_), _) => {
            (deps.sink)(PortalEvent::LockScreenProgress(LockProgressView::Waiting));
            outcome_of((deps.elevate)(ElevatedVerb::LockRemove))
        }
    };
    end(outcome, started)
}

/// The picture the still-image fallback sets: the theme's thumbnail drawn with the Fit on the primary monitor's size.
fn still_picture(
    deps: &Deps,
    files: &PictureFiles,
    library: &Path,
    key: &str,
    fit: LockFitView,
) -> Result<Vec<u8>, LockApplyOutcome> {
    let thumbnail = thumbnail_file(library, key).map_err(|_| LockApplyOutcome::MediumMissing)?;
    let native = wallpaper_file(&thumbnail, key, &files.cache()).map_err(|_| LockApplyOutcome::Failed)?;
    let screen = (deps.screen)().ok_or_else(|| {
        tracing::warn!("lock screen apply failed: the OS reports no monitor");
        LockApplyOutcome::Failed
    })?;
    render_still(&native, fit_of(fit), screen).map_err(|error| {
        tracing::warn!(?error, "lock screen apply failed: the picture cannot be drawn");
        LockApplyOutcome::Failed
    })
}

/// Saves the person's own picture once, before the first still picture: when no still picture is set and none is held yet. The log
/// says which reader gave it. Returns whether a picture was saved now.
fn keep_previous(deps: &Deps, files: &PictureFiles) -> bool {
    if files.state().is_some() || files.previous().is_some() {
        return false;
    }
    match deps.pictures.read_current() {
        Ok(Some(current)) => match previous_extension(&current.bytes) {
            Some(extension) => match files.save_previous(&current.bytes, extension) {
                Ok(_) => {
                    match current.source {
                        PictureSource::OriginalFile => tracing::info!("lock picture previous saved from original file"),
                        PictureSource::ImageStream => tracing::info!("lock picture previous saved from image stream"),
                    }
                    true
                }
                Err(error) => {
                    tracing::warn!(%error, "lock picture previous not saved: the file cannot be written");
                    false
                }
            },
            None => {
                tracing::info!("lock picture previous unknown: the picture is not a jpg, png or bmp");
                false
            }
        },
        Ok(None) => {
            tracing::info!("lock picture previous unknown");
            false
        }
        Err(error) => {
            tracing::warn!(%error, "lock picture previous unknown: the picture cannot be read");
            false
        }
    }
}

/// One still-image Apply: the picture is drawn first (so a theme without a picture changes nothing), the person's own picture is
/// saved once, then the picture is set and remembered.
fn run_picture(
    deps: &Deps,
    choice: &LockScreenChoice,
    library: &Path,
    selected: &str,
    installed: &InstalledState,
    started: Instant,
) -> LockApplyOutcome {
    let Some(files) = deps.files() else {
        tracing::warn!("lock screen apply failed: there is no data folder for the picture");
        return end(LockApplyOutcome::Failed, started);
    };
    let key = match target_key(library, selected, choice) {
        Ok(key) => key.to_owned(),
        Err(error) => return refused(choice, error, started),
    };
    let png = match still_picture(deps, &files, library, &key, choice.fit) {
        Ok(png) => png,
        Err(outcome) => return end(outcome, started),
    };
    tracing::info!(
        "lock screen apply theme={} plan={}",
        choice.theme.escape_debug(),
        ApplyPlan::Picture.name()
    );
    // A provider that is still registered cannot play on this build: it is removed first (one prompt), and a refused or failed
    // removal changes nothing, so no picture is set and the person's own picture is not touched.
    if installed.registered {
        (deps.sink)(PortalEvent::LockScreenProgress(LockProgressView::Waiting));
        let removed = outcome_of((deps.elevate)(ElevatedVerb::LockRemove));
        if removed != LockApplyOutcome::Applied {
            return end(removed, started);
        }
    }
    let saved_now = keep_previous(deps, &files);
    let set = files
        .save_picture(&png)
        .map_err(|error| tracing::warn!(%error, "lock screen apply failed: the picture cannot be written"))
        .ok()
        .and_then(|path| {
            deps.pictures
                .set_picture(&path)
                .map_err(|error| tracing::warn!(%error, "lock screen apply failed: the OS refused the picture"))
                .ok()
        })
        .is_some();
    let state = PictureState {
        theme: key,
        fit: choice.fit,
        sync: choice.sync,
    };
    if set && files.save_state(&state).is_ok() {
        return end(LockApplyOutcome::Applied, started);
    }
    if saved_now {
        let _ = files.forget_previous();
    }
    end(LockApplyOutcome::Failed, started)
}

/// Off in the picture mode: the person's own picture is set back when one is held (and deleted after it was set), otherwise the
/// theme's picture stays and the view said so before. The picture mode is forgotten either way.
fn run_restore(deps: &Deps, files: &PictureFiles, state: &PictureState, started: Instant) -> LockApplyOutcome {
    tracing::info!(
        "lock screen apply theme={} plan={}",
        state.theme.escape_debug(),
        ApplyPlan::Restore.name()
    );
    let previous = files.previous();
    if let Some(previous) = &previous {
        if let Err(error) = deps.pictures.set_picture(previous) {
            tracing::warn!(%error, "lock screen apply failed: the OS refused the saved picture");
            return end(LockApplyOutcome::Failed, started);
        }
        tracing::info!("lock picture previous restored");
    } else {
        tracing::info!("lock picture previous not held: the theme's picture stays");
    }
    if let Err(error) = files.forget_state() {
        tracing::warn!(%error, "lock screen apply failed: the picture state cannot be removed");
        return end(LockApplyOutcome::Failed, started);
    }
    if let Err(error) = files.forget_previous().and_then(|()| files.forget_picture()) {
        tracing::warn!(%error, "lock picture files left behind");
    }
    end(LockApplyOutcome::Applied, started)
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
    use sucrose_ipc::portal::LockModeView;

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

        /// The data folder of the picture mode (beside `Library` and `App`).
        fn data(&self) -> PathBuf {
            self.0.join("Data")
        }

        /// A Video theme `key` with a 4x2 PNG thumbnail `thumb.png`.
        fn theme_with_thumbnail(&self, key: &str) {
            self.theme(key, 3, "video.mp4", Some(b"not really a video"));
            let dir = self.library().join(key);
            let info = r#"{"AppVersion":"26.10.19.0","Title":"Sample","Type":3,"Source":"video.mp4","Thumbnail":"thumb.png","License":null}"#;
            fs::write(dir.join("SucroseInfo.json"), info).expect("info");
            image::RgbImage::from_pixel(4, 2, image::Rgb([200, 30, 30]))
                .save(dir.join("thumb.png"))
                .expect("thumbnail");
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

    /// A fake of the account's lock screen picture: what it holds, what was read and what was set (with the file's bytes at the
    /// time of the call). The real OS calls are never reached by a test.
    #[derive(Default)]
    struct FakePictures {
        current: Mutex<Option<CurrentPicture>>,
        reads: Mutex<usize>,
        sets: Mutex<Vec<(PathBuf, Vec<u8>)>>,
        refuse_set: AtomicBool,
    }

    impl PictureOs for FakePictures {
        fn read_current(&self) -> Result<Option<CurrentPicture>, PlatformError> {
            *self.reads.lock().unwrap_or_else(PoisonError::into_inner) += 1;
            Ok(self.current.lock().unwrap_or_else(PoisonError::into_inner).clone())
        }

        fn set_picture(&self, path: &Path) -> Result<(), PlatformError> {
            if self.refuse_set.load(Ordering::Acquire) {
                return Err(PlatformError::Unsupported("a picture the fake refuses"));
            }
            let bytes = fs::read(path).expect("the picture file exists when it is set");
            self.sets
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((path.to_path_buf(), bytes));
            Ok(())
        }
    }

    impl FakePictures {
        fn holds(&self, bytes: &[u8], source: PictureSource) {
            *self.current.lock().unwrap_or_else(PoisonError::into_inner) = Some(CurrentPicture {
                bytes: bytes.to_vec(),
                source,
            });
        }

        fn reads(&self) -> usize {
            *self.reads.lock().unwrap_or_else(PoisonError::into_inner)
        }

        fn sets(&self) -> Vec<(PathBuf, Vec<u8>)> {
            self.sets.lock().unwrap_or_else(PoisonError::into_inner).clone()
        }
    }

    /// What the fakes recorded.
    #[derive(Clone, Default)]
    struct Record {
        asked: Arc<Mutex<Vec<ElevatedVerb>>>,
        served: Arc<Mutex<Vec<MediumHeader>>>,
        installed: Arc<Mutex<InstalledState>>,
        pictures: Arc<FakePictures>,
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
            picture: true,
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
            data: helper.parent().and_then(Path::parent).map(|root| root.join("Data")),
            helper,
            machine: machine(),
            pictures: Arc::clone(&record.pictures) as Arc<dyn PictureOs>,
            screen: Arc::new(|| Some((16, 9))),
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
    fn off_with_sync_removes_the_installed_theme_when_the_desktop_has_moved_to_another_one() {
        let scratch = Scratch::new("off-sync-moved");
        scratch.theme("Installed", 3, "installed.mp4", Some(b"installed"));
        scratch.theme("Desktop", 3, "desktop.mp4", Some(b"desktop"));
        let record = Record::default();
        record.install(InstalledState {
            registered: true,
            config: Some(LockConfig {
                enabled: true,
                theme: "Installed".to_owned(),
                ..LockConfig::default()
            }),
            status: None,
            dll_sha256: None,
        });
        // The dialog of the card "Installed" with Sync on; the desktop selected "Desktop" since the last Apply (WR-07).
        let off = LockScreenChoice {
            enable: false,
            sync: true,
            ..choice("Installed")
        };

        let seen = run_one(&scratch, &record, Ok(()), off, "Desktop");

        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        assert_eq!(
            record.asked(),
            vec![ElevatedVerb::LockRemove],
            "the installed theme is removed"
        );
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

        let view = view_of(&on(None), &machine(), false, &PictureSnapshot::default());
        assert!(view.enabled && view.sync && !view.mute && !view.applying);
        assert_eq!(view.theme, "Theme One");
        assert_eq!(view.fit, LockFitView::Center);
        assert_eq!((view.build, view.ubr), (26100, 1));
        assert_eq!(view.live, LiveSupportView::Supported, "26100 is a verified build");

        let found = view_of(
            &on(Some(status(Elements::Found, 9))),
            &machine(),
            true,
            &PictureSnapshot::default(),
        );
        assert_eq!(found.live, LiveSupportView::Supported, "found on this build");
        assert!(found.applying);
        let not_found = view_of(
            &on(Some(status(Elements::NotFound, 1))),
            &machine(),
            false,
            &PictureSnapshot::default(),
        );
        assert_eq!(
            not_found.live,
            LiveSupportView::StillImageOnly,
            "not found on this build and revision"
        );
        let unverified = Machine {
            build: 27000,
            ..machine()
        };
        assert_eq!(
            view_of(&on(None), &unverified, false, &PictureSnapshot::default()).live,
            LiveSupportView::NotChecked
        );
        let no_route = Machine {
            live: false,
            picture: false,
            ..machine()
        };
        assert_eq!(
            view_of(&on(None), &no_route, false, &PictureSnapshot::default()).live,
            LiveSupportView::Unsupported
        );

        let off = view_of(
            &InstalledState::default(),
            &machine(),
            false,
            &PictureSnapshot::default(),
        );
        assert!(
            !off.enabled && off.mute && !off.sync && off.theme.is_empty(),
            "no Config.json: the feature is off"
        );
        let unregistered = InstalledState {
            registered: false,
            ..on(None)
        };
        assert!(
            !view_of(&unregistered, &machine(), false, &PictureSnapshot::default()).enabled,
            "keys gone: off, whatever the config says"
        );
    }

    /// An installed state of a build where the lock found no element: live playback is not offered, the picture is.
    fn still_only() -> InstalledState {
        InstalledState {
            status: Some(LockStatus {
                build: 26100,
                ubr: 1,
                elements: Some(Elements::NotFound),
                ..LockStatus::default()
            }),
            ..InstalledState::default()
        }
    }

    /// A PNG's first bytes (the magic is all the service looks at).
    fn png_bytes(tail: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        bytes.extend_from_slice(tail);
        bytes
    }

    #[test]
    fn a_still_apply_saves_the_previous_picture_once_and_sets_the_theme_picture() {
        let scratch = Scratch::new("still");
        scratch.theme_with_thumbnail("Theme One");
        let record = Record::default();
        record.install(still_only());
        let own = png_bytes(b"the person's own picture");
        record.pictures.holds(&own, PictureSource::OriginalFile);
        let files = PictureFiles::new(&scratch.data());

        let seen = run_one(&scratch, &record, Ok(()), choice("Theme One"), "");

        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        assert!(record.asked().is_empty(), "the still picture raises no prompt");
        assert!(record.served().is_empty(), "no medium is served for a picture");
        let sets = record.pictures.sets();
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].0, files.picture(), "the picture of the cache folder is set");
        let drawn = image::load_from_memory(&sets[0].1).expect("a PNG").into_rgb8();
        assert_eq!(drawn.dimensions(), (16, 9), "the primary monitor's size");
        assert_eq!(
            fs::read(files.previous().expect("the previous picture is held")).expect("readable"),
            own,
            "the person's own picture is saved as it was"
        );
        assert!(
            files.previous().is_some_and(|path| path.ends_with("Previous.png")),
            "the extension comes from the bytes"
        );
        assert_eq!(
            files.state(),
            Some(PictureState {
                theme: "Theme One".to_owned(),
                fit: LockFitView::Fill,
                sync: false,
            })
        );
        let Some(PortalEvent::LockScreen(view)) = seen.last() else {
            panic!("a view ends the apply: {seen:?}");
        };
        assert_eq!(view.mode, LockModeView::Picture);
        assert!(view.enabled && view.previous_picture_kept && view.mute);
        assert_eq!((view.theme.as_str(), view.fit), ("Theme One", LockFitView::Fill));
        assert_eq!(view.live, LiveSupportView::StillImageOnly);

        // A second Apply sets the picture again (the picture on the lock screen is ours now) and does not read or replace the
        // person's own picture.
        record.pictures.holds(&sets[0].1, PictureSource::OriginalFile);
        let mut other = choice("Theme One");
        other.fit = LockFitView::Fit;
        let seen = run_one(&scratch, &record, Ok(()), other, "");
        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        assert_eq!(record.pictures.reads(), 1, "the person's picture is read once");
        assert_eq!(record.pictures.sets().len(), 2);
        assert_eq!(fs::read(files.previous().expect("held")).expect("readable"), own);
        assert_eq!(files.state().map(|state| state.fit), Some(LockFitView::Fit));
    }

    /// Applies the still picture of `theme` on a still-image-only build and returns the events.
    fn still_apply(scratch: &Scratch, record: &Record, theme: &str) -> Vec<PortalEvent> {
        run_one(scratch, record, Ok(()), choice(theme), "")
    }

    fn off(theme: &str) -> LockScreenChoice {
        LockScreenChoice {
            enable: false,
            ..choice(theme)
        }
    }

    fn last_view(seen: &[PortalEvent]) -> LockScreenView {
        match seen.last() {
            Some(PortalEvent::LockScreen(view)) => view.clone(),
            other => panic!("a view ends the apply: {other:?}"),
        }
    }

    #[test]
    fn the_previous_picture_falls_back_to_the_image_stream_when_the_original_file_is_unknown() {
        let scratch = Scratch::new("stream");
        scratch.theme_with_thumbnail("Theme One");
        let record = Record::default();
        record.install(still_only());
        let own = [0xFF, 0xD8, 0xFF, 0xE0, b'j', b'p', b'g'];
        record.pictures.holds(&own, PictureSource::ImageStream);

        let seen = still_apply(&scratch, &record, "Theme One");

        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        let files = PictureFiles::new(&scratch.data());
        let previous = files.previous().expect("the picture of the stream is saved");
        assert!(
            previous.ends_with("Previous.jpg"),
            "the extension comes from the bytes' magic"
        );
        assert_eq!(fs::read(previous).expect("readable"), own);
    }

    #[test]
    fn off_restores_the_saved_previous_picture_and_forgets_it() {
        let scratch = Scratch::new("restore");
        scratch.theme_with_thumbnail("Theme One");
        let record = Record::default();
        record.install(still_only());
        let own = png_bytes(b"own");
        record.pictures.holds(&own, PictureSource::OriginalFile);
        let files = PictureFiles::new(&scratch.data());
        still_apply(&scratch, &record, "Theme One");
        let held = files.previous().expect("held");

        let seen = run_one(&scratch, &record, Ok(()), off("Theme One"), "");

        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        let sets = record.pictures.sets();
        assert_eq!(sets.len(), 2, "the theme's picture, then the person's own");
        assert_eq!(sets[1].0, held, "the saved picture is set back");
        assert_eq!(sets[1].1, own);
        assert!(
            !held.exists() && files.previous().is_none(),
            "the saved copy is deleted"
        );
        assert_eq!(files.state(), None);
        assert!(!files.picture().exists(), "the theme's picture is deleted");
        assert!(record.asked().is_empty());
        let view = last_view(&seen);
        assert_eq!(view.mode, LockModeView::Off);
        assert!(!view.enabled && !view.previous_picture_kept);
    }

    #[test]
    fn off_without_a_saved_previous_picture_leaves_the_picture_and_the_view_says_so() {
        let scratch = Scratch::new("unknown");
        scratch.theme_with_thumbnail("Theme One");
        let record = Record::default();
        record.install(still_only());
        let files = PictureFiles::new(&scratch.data());
        let seen = still_apply(&scratch, &record, "Theme One");
        assert_eq!(record.pictures.reads(), 1, "the person's picture was asked for");
        let before = last_view(&seen);
        assert_eq!(before.mode, LockModeView::Picture);
        assert!(!before.previous_picture_kept, "neither reader gave a picture");
        assert!(files.previous().is_none());

        let seen = run_one(&scratch, &record, Ok(()), off("Theme One"), "");

        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        assert_eq!(
            record.pictures.sets().len(),
            1,
            "nothing is set back: the theme's picture stays"
        );
        assert_eq!(files.state(), None);
        assert_eq!(last_view(&seen).mode, LockModeView::Off);
        // The next Apply asks again: the unknown picture was not "saved".
        still_apply(&scratch, &record, "Theme One");
        assert_eq!(record.pictures.reads(), 2);
    }

    #[test]
    fn still_image_only_with_a_registered_provider_removes_it_first_and_a_refusal_changes_nothing() {
        let scratch = Scratch::new("registered");
        scratch.theme_with_thumbnail("Theme One");
        let registered = InstalledState {
            registered: true,
            config: Some(LockConfig {
                enabled: true,
                theme: "Theme One".to_owned(),
                ..LockConfig::default()
            }),
            ..still_only()
        };
        let files = PictureFiles::new(&scratch.data());
        for (answer, expected) in [
            (Err(ElevateError::UacRefused), LockApplyOutcome::Refused),
            (Err(ElevateError::Failed("no".to_owned())), LockApplyOutcome::Failed),
        ] {
            let record = Record::default();
            record.install(registered.clone());
            record.pictures.holds(&png_bytes(b"own"), PictureSource::OriginalFile);

            let seen = run_one(&scratch, &record, answer, choice("Theme One"), "");

            assert_eq!(outcome(&seen), expected);
            assert_eq!(
                record.asked(),
                vec![ElevatedVerb::LockRemove],
                "one removal, nothing else"
            );
            assert!(record.pictures.sets().is_empty(), "no picture is set");
            assert_eq!(record.pictures.reads(), 0, "the person's picture is not touched either");
            assert_eq!((files.state(), files.previous()), (None, None));
        }

        let record = Record::default();
        record.install(registered);
        record.pictures.holds(&png_bytes(b"own"), PictureSource::OriginalFile);
        let seen = still_apply(&scratch, &record, "Theme One");
        assert_eq!(outcome(&seen), LockApplyOutcome::Applied);
        assert_eq!(record.asked(), vec![ElevatedVerb::LockRemove]);
        assert_eq!(record.pictures.sets().len(), 1, "the picture is set after the removal");
        assert!(
            seen.iter()
                .any(|event| matches!(event, PortalEvent::LockScreenProgress(LockProgressView::Waiting))),
            "the person is told the prompt is up"
        );
    }

    #[test]
    fn a_platform_without_either_lock_screen_capability_reports_unsupported() {
        let scratch = Scratch::new("unsupported");
        scratch.theme_with_thumbnail("Theme One");
        let record = Record::default();
        let (mut deps, events) = deps_with(&record, scratch.helper(), recording_elevate(&record, Ok(())));
        deps.machine = Machine {
            live: false,
            picture: false,
            ..machine()
        };
        let worker = LockScreenWorker::new(deps);
        assert_eq!(worker.view().live, LiveSupportView::Unsupported);
        assert_eq!(worker.view().mode, LockModeView::Off);

        worker.apply(choice("Theme One"), scratch.library(), String::new());
        let seen = until_view(&events);
        assert_eq!(outcome(&seen), LockApplyOutcome::Failed);
        worker.apply(off("Theme One"), scratch.library(), String::new());
        assert_eq!(outcome(&until_view(&events)), LockApplyOutcome::Failed);
        assert!(
            record.asked().is_empty() && record.served().is_empty(),
            "no call is made"
        );
        assert!(record.pictures.sets().is_empty() && record.pictures.reads() == 0);
    }
}
