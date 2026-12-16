//! The setup window (SVC-04, D-07): one GPUI window with one page at a time (start, consent, progress, done, error) in the OS language.
//!
//! The window checks its own package first ([`first_page`]): a build without a payload (every dev build) opens on the error page before
//! the single-instance lock, [`Host::installed`] or any other access to the install folder. Everything the window does to the machine
//! goes through [`Host`], so the tests run it on a fake and never touch a real install, the settings or the clipboard.

use std::{
    borrow::Cow,
    cmp::Ordering,
    fmt,
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU8, Ordering as AtomicOrdering},
    },
    time::Duration,
};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, Theme, ThemeMode as ThemeShade, ThemeRegistry, TitleBar,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::*;

use crate::{
    consent::ConsentChoice,
    i18n::Texts,
    install::{InstallError, InstallReport, Stage},
    layout::Installed,
};
use pages::{ConsentPage, DonePage, ErrorKind, ErrorPage, ProgressPage, StartKind, StartPage};

pub mod host;
pub mod pages;
pub mod policy;
pub mod uninstall;

/// The page shown; its name is what the setup log records (`setup page=<Page>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// An existing install was found.
    Start,
    /// The privacy question with the policy.
    Consent,
    /// The install runs.
    Progress,
    /// The install finished.
    Done,
    /// Setup stopped.
    Error,
}

impl fmt::Display for Page {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Start => "Start",
            Self::Consent => "Consent",
            Self::Progress => "Progress",
            Self::Done => "Done",
            Self::Error => "Error",
        })
    }
}

/// The state of the window: the page and what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// See [`Page::Start`].
    Start(StartPage),
    /// See [`Page::Consent`].
    Consent(ConsentPage),
    /// See [`Page::Progress`].
    Progress(ProgressPage),
    /// See [`Page::Done`].
    Done(DonePage),
    /// See [`Page::Error`].
    Error(ErrorPage),
}

impl State {
    /// The page of this state.
    #[must_use]
    pub const fn page(&self) -> Page {
        match self {
            Self::Start(_) => Page::Start,
            Self::Consent(_) => Page::Consent,
            Self::Progress(_) => Page::Progress,
            Self::Done(_) => Page::Done,
            Self::Error(_) => Page::Error,
        }
    }
}

/// What the package says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadFacts {
    /// The version the package installs.
    pub version: String,
    /// The architecture it is built for.
    pub arch: String,
}

impl PayloadFacts {
    /// What stands in when the package cannot be read: this setup's own version and architecture.
    #[must_use]
    pub fn own() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
        }
    }
}

/// Everything the window asks of the machine. The real one is [`host::RealHost`]; a test passes a fake.
pub trait Host: Send + Sync + 'static {
    /// Opens and verifies the package this setup carries. Called first, before any other method.
    ///
    /// # Errors
    /// The package is missing or damaged (the sentence goes into the error details).
    fn payload(&self) -> Result<PayloadFacts, String>;
    /// What the install root holds. Only called after [`Host::payload`] succeeded.
    fn installed(&self) -> Installed;
    /// Whether a classic Priority startup entry exists (the permission notice).
    fn classic_priority(&self) -> bool;
    /// Whether the Visual C++ runtime is missing or too old on this PC, so setup installs it (the permission notice). Only asked for the
    /// start page.
    fn runtime_missing(&self) -> bool;
    /// Whether the settings already hold an answer to the data question (or a migrated classic setting with both switches off).
    fn consent_answered(&self) -> bool;
    /// Runs the install (it takes the single-instance lock) and reports each stage.
    ///
    /// # Errors
    /// Whatever [`crate::install::run_install`] returns.
    fn install(&self, progress: &mut dyn FnMut(Stage)) -> Result<InstallReport, InstallError>;
    /// Stores the answer to the data question (`consent::store`); called once the processes are stopped.
    ///
    /// # Errors
    /// The settings file cannot be written (the sentence is logged; the install goes on and the Portal asks at its first start).
    fn store_consent(&self, choice: ConsentChoice) -> Result<(), String>;
    /// Starts the installed Sucrose.
    ///
    /// # Errors
    /// The program could not be started.
    fn start_sucrose(&self) -> Result<(), String>;
    /// Whether a process runs from the install's App folder (the service or any other program of the install). A process list that
    /// cannot be read counts as running, so the setup never starts a second service on a guess.
    fn sucrose_running(&self) -> bool;
}

/// The first state of the window and what the package said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Startup {
    /// The first page.
    pub state: State,
    /// The package facts (this setup's own when the package could not be read).
    pub facts: PayloadFacts,
}

/// Compares two dotted version texts number by number (`26.12.15.1`); a part that is not a number counts as 0.
#[must_use]
pub fn compare_versions(left: &str, right: &str) -> Ordering {
    let parts = |text: &str| -> Vec<u64> { text.split('.').map(|part| part.trim().parse().unwrap_or(0)).collect() };
    let (left, right) = (parts(left), parts(right));
    let length = left.len().max(right.len());
    (0..length)
        .map(|index| {
            left.get(index)
                .copied()
                .unwrap_or(0)
                .cmp(&right.get(index).copied().unwrap_or(0))
        })
        .find(|order| *order != Ordering::Equal)
        .unwrap_or(Ordering::Equal)
}

/// The first page. The package is checked first: when it cannot be read the answer is the error page and the host is asked nothing
/// else. An update started by the updater opens on the progress page; a first install on the consent page (or the progress page when
/// the settings already hold an answer); an existing install on the start page.
pub fn first_page(update: bool, host: &dyn Host) -> Startup {
    let facts = match host.payload() {
        Ok(facts) => facts,
        Err(reason) => {
            let own = PayloadFacts::own();
            return Startup {
                state: State::Error(ErrorPage {
                    kind: ErrorKind::Damaged,
                    version: own.version.clone(),
                    architecture: own.arch.clone(),
                    details: reason,
                }),
                facts: own,
            };
        }
    };
    let state = if update {
        State::Progress(ProgressPage::new(true))
    } else {
        match host.installed() {
            Installed::None => {
                if host.consent_answered() {
                    State::Progress(ProgressPage::new(false))
                } else {
                    State::Consent(ConsentPage::default())
                }
            }
            Installed::Classic | Installed::Both => State::Start(StartPage {
                kind: StartKind::Classic {
                    version: facts.version.clone(),
                },
                permission_notice: host.classic_priority(),
                runtime_notice: host.runtime_missing(),
            }),
            Installed::Rust { version } => State::Start(StartPage {
                kind: if compare_versions(&version, &facts.version) == Ordering::Equal {
                    StartKind::Same { version }
                } else {
                    StartKind::Older {
                        old: version,
                        new: facts.version.clone(),
                    }
                },
                permission_notice: false,
                runtime_notice: host.runtime_missing(),
            }),
        }
    };
    Startup { state, facts }
}

/// The error page of a failed install: one arm per [`InstallError`].
#[must_use]
pub fn error_page(error: &InstallError, facts: &PayloadFacts) -> ErrorPage {
    let kind = match error {
        InstallError::AlreadyRunning => ErrorKind::AlreadyRunning,
        InstallError::MissingRequired(_) => ErrorKind::Incomplete,
        InstallError::Package(_) => ErrorKind::Package,
        InstallError::Io { .. } => ErrorKind::Files,
        InstallError::Os(_) => ErrorKind::Processes,
        InstallError::RolledBack(_) => ErrorKind::RolledBack,
        InstallError::PermissionRefused => ErrorKind::PermissionRefused,
        InstallError::StartupUnreadable(_) => ErrorKind::StartupUnreadable,
        InstallError::RuntimeRefused => ErrorKind::RuntimeRefused,
        InstallError::RuntimeFailed(_) => ErrorKind::RuntimeFailed,
    };
    // The runtime failure's sentence carries the reason itself, so its details are the reason alone.
    let details = match error {
        InstallError::RuntimeFailed(reason) => reason.clone(),
        other => other.to_string(),
    };
    ErrorPage {
        kind,
        version: facts.version.clone(),
        architecture: facts.arch.clone(),
        details,
    }
}

/// How far the install is when it enters `stage`.
#[must_use]
pub const fn stage_percent(stage: Stage) -> u8 {
    match stage {
        Stage::Unpacking => 10,
        Stage::Checking => 40,
        Stage::InstallingRuntime => 47,
        Stage::Closing => 55,
        Stage::ReplacingClassic => 65,
        Stage::Finishing => 75,
        Stage::MovingStartup => 85,
        Stage::Shortcuts => 95,
    }
}

/// Whether `stage` is part of the swap: from the first of these on Stop Setup is gone and the choice of the window is stored.
#[must_use]
pub const fn starts_swap(stage: Stage) -> bool {
    !matches!(
        stage,
        Stage::Unpacking | Stage::Checking | Stage::InstallingRuntime | Stage::Closing
    )
}

/// Decides between Stop Setup and the swap: whichever comes first wins, so setup never stops after the swap began and never swaps after
/// it was stopped.
#[derive(Debug)]
pub struct StopGate(AtomicU8);

const GATE_OPEN: u8 = 0;
const GATE_STOPPED: u8 = 1;
const GATE_COMMITTED: u8 = 2;

impl Default for StopGate {
    fn default() -> Self {
        Self::new()
    }
}

impl StopGate {
    /// A gate that has decided nothing.
    #[must_use]
    pub const fn new() -> Self {
        Self(AtomicU8::new(GATE_OPEN))
    }

    /// The install reaches the swap: true when it may go on (not stopped before).
    pub fn commit(&self) -> bool {
        match self.0.compare_exchange(
            GATE_OPEN,
            GATE_COMMITTED,
            AtomicOrdering::SeqCst,
            AtomicOrdering::SeqCst,
        ) {
            Ok(_) => true,
            Err(current) => current == GATE_COMMITTED,
        }
    }

    /// The person stops setup: true when it is stopped (the swap has not begun).
    pub fn stop(&self) -> bool {
        match self
            .0
            .compare_exchange(GATE_OPEN, GATE_STOPPED, AtomicOrdering::SeqCst, AtomicOrdering::SeqCst)
        {
            Ok(_) => true,
            Err(current) => current == GATE_STOPPED,
        }
    }

    /// Whether the swap has begun.
    #[must_use]
    pub fn committed(&self) -> bool {
        self.0.load(AtomicOrdering::SeqCst) == GATE_COMMITTED
    }

    /// Whether setup was stopped (before the swap): the install thread must not close anything or swap.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.0.load(AtomicOrdering::SeqCst) == GATE_STOPPED
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The end of a run (G-05-11a)
// ---------------------------------------------------------------------------------------------------------------------------------

/// The exit code of an install that was done (the maintainer's ruling: 0 when an install happened).
pub const EXIT_OK: u8 = 0;
/// The exit code of a run that installed nothing: it failed, was refused, was stopped or could not open its window.
pub const EXIT_FAILED: u8 = 1;

/// How far an install got when it ended, as far as the end of an `--update` run cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateEnd {
    /// The new program is installed.
    Installed,
    /// The install ended, was stopped or never began before the swap: the previous program files are untouched.
    BeforeSwap,
    /// The install failed after the swap began: the rollback of the install already started the previous service.
    AfterSwap,
    /// Another setup holds the lock of this root and owns the install.
    OtherSetup,
}

impl UpdateEnd {
    /// The end an install result is. One arm per error, so a new [`InstallError`] must be placed here.
    #[must_use]
    pub const fn of(result: &Result<InstallReport, InstallError>) -> Self {
        match result {
            Ok(_) => Self::Installed,
            Err(InstallError::AlreadyRunning) => Self::OtherSetup,
            Err(InstallError::RolledBack(_) | InstallError::PermissionRefused) => Self::AfterSwap,
            Err(
                InstallError::MissingRequired(_)
                | InstallError::Package(_)
                | InstallError::Io { .. }
                | InstallError::Os(_)
                | InstallError::StartupUnreadable(_)
                | InstallError::RuntimeRefused
                | InstallError::RuntimeFailed(_),
            ) => Self::BeforeSwap,
        }
    }
}

/// What an `--update` run does once its install ended, and the exit code of the run (0 when it installed, 1 when it did not).
///
/// The updater's service leaves for the setup, so an end before the swap would leave the user without Sucrose: the setup starts the
/// intact `App\sucrose.exe` again when no process runs from `App\` (a second sucrose.exe would only ask the running service to open
/// the Portal). Nothing is started beside another setup, which owns the install, or after the swap, where the rollback already started
/// the previous service. The legacy order was the same in effect: the C# Update window only started the Bundle and the Bundle closed
/// Sucrose itself once its window had rendered, so a Bundle that could not draw left Sucrose running (maintainer decision 2026-12-15,
/// 'Eski sıra + kurtarma').
pub fn finish_update(host: &dyn Host, end: UpdateEnd) -> u8 {
    match end {
        UpdateEnd::Installed => return EXIT_OK,
        UpdateEnd::BeforeSwap => {
            if host.sucrose_running() {
                tracing::info!("setup leaves Sucrose running, the update did not install");
            } else {
                match host.start_sucrose() {
                    Ok(()) => tracing::info!("setup started Sucrose again after an update that did not install"),
                    Err(error) => {
                        tracing::warn!(%error, "setup could not start Sucrose again after an update that did not install")
                    }
                }
            }
        }
        UpdateEnd::AfterSwap => {
            tracing::info!("the update did not install, the rollback started the previous service");
        }
        UpdateEnd::OtherSetup => {
            tracing::info!("another setup owns the install, this run starts nothing");
        }
    }
    EXIT_FAILED
}

/// A silent run (`-s`, `/s`, `-silent`, `/silent`, the updater's `--update -s`), and the silent fallback of a window that cannot open:
/// installs with no window and returns the exit code. With `update` the end goes through [`finish_update`].
pub fn run_silent(host: &dyn Host, update: bool) -> u8 {
    let result = host.install(&mut |_| {});
    if let Err(error) = &result {
        tracing::error!(%error, "setup failed");
    }
    if update {
        return finish_update(host, UpdateEnd::of(&result));
    }
    if result.is_ok() { EXIT_OK } else { EXIT_FAILED }
}

/// How long the setup waits for a stopped install to be quiet: [`crate::install::STOP_WAIT`] (10 s) plus the 5 s wait after a terminate
/// plus a margin. It matters inside the Closing stage and while a launched install has not decided the setup lock yet (the real host
/// verifies its package first); before the Closing stage the gate keeps the thread from touching Sucrose.
pub const QUIET_WAIT: Duration = Duration::from_secs(20);

/// Whether `stage` comes before the Closing stage, so nothing was closed yet.
const fn is_before_closing(stage: Stage) -> bool {
    matches!(stage, Stage::Unpacking | Stage::Checking | Stage::InstallingRuntime)
}

#[derive(Debug, Default)]
struct TrackerState {
    /// The last stage the install thread entered (a stage the stopped gate parked at is not entered).
    stage: Option<Stage>,
    /// The stage the install thread parked at because setup was stopped.
    parked: Option<Stage>,
    /// How the install ended.
    end: Option<UpdateEnd>,
    /// The window launched an install thread for this tracker; until it enters a stage or ends it has not decided the setup lock.
    launched: bool,
}

/// What the install thread did, shared by the install thread, the window and `main`: after the window closes the setup asks it whether the
/// install is quiet (parked or finished) before it decides whether Sucrose must be started again ([`finish_update`]). The window marks the
/// tracker launched before the install thread runs.
#[derive(Debug, Default)]
pub struct RunTracker {
    state: Mutex<TrackerState>,
    changed: Condvar,
}

impl RunTracker {
    fn state(&self) -> MutexGuard<'_, TrackerState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The window is about to hand an install thread to its runner.
    pub fn launch(&self) {
        self.state().launched = true;
        self.changed.notify_all();
    }

    /// Whether an install thread was launched for this tracker.
    #[must_use]
    pub fn launched(&self) -> bool {
        self.state().launched
    }

    /// The install thread entered `stage`.
    pub fn enter(&self, stage: Stage) {
        self.state().stage = Some(stage);
        self.changed.notify_all();
    }

    /// The install thread parks at `stage` because setup was stopped; it never goes on.
    pub fn park(&self, stage: Stage) {
        self.state().parked = Some(stage);
        self.changed.notify_all();
    }

    /// The install ended.
    pub fn finish(&self, end: UpdateEnd) {
        self.state().end = Some(end);
        self.changed.notify_all();
    }

    /// The stage the install thread parked at, when it parked.
    #[must_use]
    pub fn parked_at(&self) -> Option<Stage> {
        self.state().parked
    }

    /// How the install ended once the install thread is quiet, waiting at most `timeout` while that is not decided yet.
    ///
    /// Finished: its end. Parked, a stage before Closing, or no install launched: before the swap at once (the stopped gate parks the
    /// thread before it closes anything). A launched install that has not entered a stage is waited for: only its first stage (this setup
    /// holds `Setup.lock`, because `run_install` takes the lock before it reports any stage) or its end (`AlreadyRunning`: another setup
    /// owns the install, nothing is started) tells whether this setup owns the install. Not quiet when `timeout` ends: a WARN, then
    /// before the swap for no stage or Closing, after the swap for a swap stage. A thread that never ran (the runner could not start it)
    /// costs one timeout and is decided before the swap.
    #[must_use]
    pub fn wait_quiet(&self, timeout: Duration) -> UpdateEnd {
        let quiet = |state: &TrackerState| {
            state.end.is_some() || state.parked.is_some() || state.stage.map_or(!state.launched, is_before_closing)
        };
        let guard = self.state();
        let (state, _) = self
            .changed
            .wait_timeout_while(guard, timeout, |state| !quiet(state))
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(end) = state.end {
            return end;
        }
        if quiet(&state) {
            return UpdateEnd::BeforeSwap;
        }
        tracing::warn!(stage = ?state.stage, launched = state.launched, "the install is not quiet after the wait, the setup decides without it");
        if state.stage.is_none_or(|stage| stage == Stage::Closing) {
            UpdateEnd::BeforeSwap
        } else {
            UpdateEnd::AfterSwap
        }
    }
}

/// The tracker of the latest install the window began (Try Again begins a new one).
type TrackerSlot = Arc<Mutex<Option<Arc<RunTracker>>>>;

/// How the window run ended.
#[derive(Debug)]
pub enum WindowEnd {
    /// The window could not be created.
    NotOpened,
    /// The window was shown and closed; the tracker tells how its install ended.
    Closed(Arc<RunTracker>),
}

/// What the setup does once its window run ended, and the exit code of the run. The exit code is 1 when nothing was installed and 0
/// when an install happened (maintainer 2026-12-15, 'Kurulduysa 0'): a window that cannot open exits 1, except in an `--update` run, which
/// installs with the silent engine and exits with that install's outcome; a window the person ends keeps 0 outside an update. An
/// `--update` run whose install ended before the swap starts Sucrose again ([`finish_update`], G-05-11a).
pub fn after_window(host: &dyn Host, end: WindowEnd, update: bool) -> u8 {
    match end {
        WindowEnd::NotOpened if update => {
            tracing::warn!("setup window cannot open, the update installs without it");
            run_silent(host, true)
        }
        WindowEnd::NotOpened => EXIT_FAILED,
        WindowEnd::Closed(tracker) if update => finish_update(host, tracker.wait_quiet(QUIET_WAIT)),
        WindowEnd::Closed(_) => EXIT_OK,
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The window
// ---------------------------------------------------------------------------------------------------------------------------------

/// The width of the window (UI-SPEC "Installer window").
pub const WINDOW_WIDTH: f32 = 520.0;

/// The height of the window on `page`: 360 to 480 px, by how much the page holds; beyond it the body scrolls.
#[must_use]
pub const fn window_height(page: Page) -> f32 {
    match page {
        Page::Start => 400.0,
        Page::Consent => 480.0,
        Page::Progress | Page::Done => 360.0,
        Page::Error => 420.0,
    }
}

/// The Sucrose themes of the Portal, so the setup looks like the app it installs.
const SUCROSE_THEMES: &str = include_str!("../../../sucrose-portal/themes/sucrose.json");
const LOGO: &[u8] = include_bytes!("../../assets/Logo.png");
/// The asset path of the logo.
pub const LOGO_ASSET: &str = "logo.png";

/// The asset source of the window: the logo and the default component icons.
pub struct SetupAssets;

impl AssetSource for SetupAssets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        if path == LOGO_ASSET {
            return Ok(Some(Cow::Borrowed(LOGO)));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

/// Text alignment by the layout direction of the window.
pub(crate) trait StartText: Styled + Sized {
    /// Aligns the text to the start edge: left in LTR, right in RTL. The alignment is inherited by the children.
    fn text_start_in(self, rtl: bool) -> Self {
        if rtl { self.text_right() } else { self.text_left() }
    }
}

impl<T: Styled> StartText for T {}

/// The title-bar close mark of the setup and uninstaller windows: the ghost close button, with the left press stopped on the element
/// around it. On Windows the bar's drag area answers `HTCAPTION` over its children, so the press arrives as a caption press and
/// gpui-pre-windows hands it to `DefWindowProc`, whose move handling swallows the release; the button alone only prevents the default,
/// so one click was lost (G-05-18). The caller's `on_click` decides whether the window closes (`may_close`).
pub(crate) fn title_close_mark(
    selector: &'static str,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .debug_selector(|| selector.to_string())
        .flex_none()
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .child(
            Button::new(selector)
                .ghost()
                .small()
                .icon(Icon::new(IconName::WindowClose))
                .on_click(on_click),
        )
}

/// A horizontal row whose first child sits on the start edge: left to right in LTR, reversed in RTL (D-23).
pub(crate) fn row(rtl: bool) -> Div {
    let row = h_flex();
    if rtl { row.flex_row_reverse() } else { row }
}

/// Registers the Sucrose light and dark themes and applies the one the OS shows (the theme follows the OS).
fn install_theme(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    if let Err(error) = registry.load_themes_from_str(SUCROSE_THEMES) {
        tracing::error!(%error, "the Sucrose themes cannot be read, the default colors stay");
        return;
    }
    let light = registry.themes().get(&SharedString::from("Sucrose Light")).cloned();
    let dark = registry.themes().get(&SharedString::from("Sucrose Dark")).cloned();
    let (Some(light), Some(dark)) = (light, dark) else {
        tracing::error!("the Sucrose theme file lacks its light or dark theme, the default colors stay");
        return;
    };
    let theme = Theme::global_mut(cx);
    theme.light_theme = light;
    theme.dark_theme = dark;
    let shade = if matches!(
        cx.window_appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    ) {
        ThemeShade::Dark
    } else {
        ThemeShade::Light
    };
    Theme::change(shade, None, cx);
}

/// Puts text on the clipboard.
pub type CopySink = Rc<dyn Fn(String, &mut App)>;

/// Runs a job off the window's thread.
pub type JobRunner = Rc<dyn Fn(Box<dyn FnOnce() + Send>)>;

/// What the window does outside itself: the clipboard and the install thread.
#[derive(Clone)]
pub struct Actions {
    /// Puts text on the clipboard (Copy Error Details).
    pub copy: CopySink,
    /// Runs the install off the window's thread.
    pub spawn: JobRunner,
}

impl Actions {
    /// The real ones: the system clipboard and a thread of its own for the install.
    #[must_use]
    pub fn system() -> Self {
        Self {
            copy: Rc::new(|text, cx| cx.write_to_clipboard(ClipboardItem::new_string(text))),
            spawn: Rc::new(|job| {
                if let Err(error) = std::thread::Builder::new().name("setup-install".to_owned()).spawn(job) {
                    tracing::error!(%error, "setup cannot start its install thread");
                }
            }),
        }
    }
}

/// What the install thread tells the window.
enum Message {
    /// The install entered a stage.
    Stage(Stage),
    /// The install ended.
    Finished(Result<InstallReport, InstallError>),
}

/// The body of the install thread: runs the install and reports it. The choice of the consent page is stored once, when the install
/// reaches the swap (the processes are stopped by then), through the same gate that decides Stop Setup, so a stopped setup stores nothing.
fn run_install_thread(
    host: &dyn Host,
    gate: &StopGate,
    choice: Option<ConsentChoice>,
    sender: &async_channel::Sender<Message>,
    tracker: &RunTracker,
) {
    let mut stored = false;
    let result = host.install(&mut |stage| {
        // Setup was stopped before the swap, or before it closed anything: the window is closing and the process ends with it.
        if starts_swap(stage) {
            if !gate.commit() {
                tracker.park(stage);
                park_for_good();
            }
            if !stored {
                stored = true;
                if let Some(choice) = choice {
                    match host.store_consent(choice) {
                        Ok(()) => tracing::info!("setup consent answer stored"),
                        Err(error) => tracing::warn!(%error, "setup could not store the consent answer, the Portal asks at its first start"),
                    }
                }
            }
        } else if stage == Stage::Closing && gate.is_stopped() {
            // A stop before the Closing stage closes nothing: Sucrose keeps running (G-05-11a).
            tracker.park(stage);
            park_for_good();
        }
        tracker.enter(stage);
        let _ = sender.try_send(Message::Stage(stage));
    });
    tracker.finish(UpdateEnd::of(&result));
    let _ = sender.try_send(Message::Finished(result));
}

/// Parks the install thread for good: the process ends with the window.
fn park_for_good() -> ! {
    loop {
        std::thread::park();
    }
}

/// The setup window: one entity, one page at a time.
pub struct SetupWindow {
    host: Arc<dyn Host>,
    texts: Texts,
    facts: PayloadFacts,
    state: State,
    /// The answer of the consent page, kept until the swap.
    choice: Option<ConsentChoice>,
    gate: Arc<StopGate>,
    actions: Actions,
    /// The page the window was last sized for.
    sized_for: Option<Page>,
    /// An update started by the updater: the progress title says Updating.
    updating: bool,
    /// The privacy policy section, plain text lines.
    policy: String,
    run: Option<Task<()>>,
    /// The tracker of the latest install this window began, for the end of an --update run.
    tracker_slot: TrackerSlot,
}

impl SetupWindow {
    /// A window on the first page `startup` chose; a first state of Progress starts the install at once.
    pub fn new(host: Arc<dyn Host>, startup: Startup, texts: Texts, actions: Actions, cx: &mut Context<Self>) -> Self {
        Self::with_tracker_slot(host, startup, texts, actions, TrackerSlot::default(), cx)
    }

    /// [`SetupWindow::new`] with the slot the tracker of each install is put in, so the process can ask how the install ended.
    fn with_tracker_slot(
        host: Arc<dyn Host>,
        startup: Startup,
        texts: Texts,
        actions: Actions,
        tracker_slot: TrackerSlot,
        cx: &mut Context<Self>,
    ) -> Self {
        let updating = matches!(startup.state, State::Progress(ProgressPage { updating: true, .. }));
        let mut window = Self {
            host,
            texts,
            facts: startup.facts,
            state: startup.state,
            choice: None,
            gate: Arc::new(StopGate::new()),
            actions,
            sized_for: None,
            updating,
            policy: policy::new_app_section(),
            run: None,
            tracker_slot,
        };
        tracing::info!("setup page={}", window.state.page());
        if matches!(window.state, State::Progress(_)) {
            window.begin_install(cx);
        }
        window
    }

    /// The state the window shows.
    #[must_use]
    pub const fn state(&self) -> &State {
        &self.state
    }

    /// The gate that decides Stop Setup against the swap.
    #[must_use]
    pub fn gate(&self) -> &StopGate {
        &self.gate
    }

    fn show(&mut self, state: State, cx: &mut Context<Self>) {
        self.state = state;
        tracing::info!("setup page={}", self.state.page());
        cx.notify();
    }

    /// Starts the install on its own thread and listens to it.
    fn begin_install(&mut self, cx: &mut Context<Self>) {
        self.gate = Arc::new(StopGate::new());
        let (sender, receiver) = async_channel::unbounded::<Message>();
        let host = Arc::clone(&self.host);
        let gate = Arc::clone(&self.gate);
        let choice = self.choice;
        let tracker = Arc::new(RunTracker::default());
        // Launched before the slot holds it and before the thread runs: a stop never sees an unlaunched tracker of a begun install.
        tracker.launch();
        *self.tracker_slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&tracker));
        self.run = Some(cx.spawn(async move |this, cx| {
            while let Ok(message) = receiver.recv().await {
                if this.update(cx, |this, cx| this.on_message(message, cx)).is_err() {
                    break;
                }
            }
        }));
        (self.actions.spawn)(Box::new(move || {
            run_install_thread(host.as_ref(), &gate, choice, &sender, &tracker)
        }));
    }

    fn on_message(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Stage(stage) => {
                if let State::Progress(page) = &mut self.state {
                    page.stage = Some(stage);
                    page.percent = stage_percent(stage);
                    page.swap_started |= starts_swap(stage);
                    cx.notify();
                }
            }
            Message::Finished(Ok(report)) => {
                tracing::info!(version = %report.version, "setup finished");
                self.show(
                    State::Done(DonePage {
                        version: report.version,
                        warnings: report.warnings,
                    }),
                    cx,
                );
            }
            Message::Finished(Err(error)) => {
                tracing::error!(%error, "setup failed");
                let page = error_page(&error, &self.facts);
                self.show(State::Error(page), cx);
            }
        }
    }

    /// The primary button of the start page: the consent page when the question is still open, else the install.
    fn continue_from_start(&mut self, cx: &mut Context<Self>) {
        if self.host.consent_answered() {
            self.show(State::Progress(ProgressPage::new(self.updating)), cx);
            self.begin_install(cx);
        } else {
            self.show(State::Consent(ConsentPage::default()), cx);
        }
    }

    /// Continue on the consent page: the switches as shown are kept and the install starts; the answer is stored at the swap.
    fn continue_from_consent(&mut self, cx: &mut Context<Self>) {
        let State::Consent(page) = &self.state else {
            return;
        };
        self.choice = Some(ConsentChoice {
            error_reporting: page.error_reporting,
            usage_statistics: page.usage_statistics,
        });
        self.show(State::Progress(ProgressPage::new(self.updating)), cx);
        self.begin_install(cx);
    }

    /// Turns the Automatic Error Reporting switch.
    fn toggle_error_reporting(&mut self, value: bool, cx: &mut Context<Self>) {
        if let State::Consent(page) = &mut self.state {
            page.error_reporting = value;
            cx.notify();
        }
    }

    /// Turns the Share Usage Statistics switch.
    fn toggle_usage_statistics(&mut self, value: bool, cx: &mut Context<Self>) {
        if let State::Consent(page) = &mut self.state {
            page.usage_statistics = value;
            cx.notify();
        }
    }

    /// Stop Setup: ends setup when the swap has not begun.
    fn stop(&mut self, window: &mut Window) {
        if self.gate.stop() {
            tracing::info!("setup stopped by the person before the swap");
            window.remove_window();
        }
    }

    /// Try Again: the install runs again from the beginning.
    fn try_again(&mut self, cx: &mut Context<Self>) {
        self.show(State::Progress(ProgressPage::new(self.updating)), cx);
        self.begin_install(cx);
    }

    /// Copy Error Details: the version, the architecture, the reason and the technical text, in English, for a bug report.
    fn copy_error(&mut self, cx: &mut Context<Self>) {
        let State::Error(page) = &self.state else {
            return;
        };
        let reason = crate::i18n::tr_with_in("en", page.kind.key(), &[("reason", &page.details)], false);
        let text = format!(
            "Sucrose Setup {}, {}\n{}\n{}",
            page.version, page.architecture, reason, page.details
        );
        (self.actions.copy)(text, cx);
    }

    /// Start Sucrose: starts the installed program and closes setup.
    fn start_sucrose(&mut self, window: &mut Window) {
        if let Err(error) = self.host.start_sucrose() {
            tracing::warn!(%error, "setup could not start Sucrose");
        }
        window.remove_window();
    }

    /// Whether the window may close: before the swap it stops setup, after it the request is ignored; on any other page it closes.
    pub fn may_close(&self) -> bool {
        match self.state {
            State::Progress(_) => self.gate.stop(),
            _ => true,
        }
    }

    /// The title bar: the logo and the title, and the close mark only (no minimize or maximize: the window is neither). The mark is
    /// the window's own, because it must go through [`SetupWindow::may_close`]: closing before the swap stops setup, after it is ignored.
    fn title_bar(&self, cx: &mut Context<Self>) -> TitleBar {
        let rtl = self.texts.rtl();
        let bar = TitleBar::new().window_controls(false);
        let bar = if rtl { bar.pl(px(0.)).pr(px(12.)) } else { bar };
        let title = row(rtl)
            .flex_1()
            .items_center()
            .gap_2()
            .child(img(SharedString::from(LOGO_ASSET)).w(px(16.)).h(px(16.)).flex_none())
            .child(
                div()
                    .debug_selector(|| "window-title".to_string())
                    .text_xs()
                    .child(self.texts.tr("Setup.WindowTitle")),
            );
        let close = title_close_mark(
            "setup-title-close",
            cx.listener(|this, _, window, _| {
                if this.may_close() {
                    window.remove_window();
                }
            }),
        );
        bar.child(row(rtl).w_full().items_center().child(title).child(close))
    }
}

impl Render for SetupWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.state.page();
        if self.sized_for != Some(page) {
            self.sized_for = Some(page);
            window.resize(size(px(WINDOW_WIDTH), px(window_height(page))));
        }
        let background = cx.theme().background;
        let foreground = cx.theme().foreground;
        let body = self.page_body(cx);
        let title_bar = self.title_bar(cx);
        v_flex()
            .size_full()
            .bg(background)
            .text_color(foreground)
            .child(title_bar)
            .child(body)
    }
}

/// The monitor under the pointer, when the OS tells where the pointer is.
fn display_under_pointer(cx: &App) -> Option<DisplayId> {
    let (x, y) = sucrose_platform::cursor_position()?;
    let at = point(px(x as f32), px(y as f32));
    cx.displays()
        .into_iter()
        .find(|display| display.bounds().contains(&at))
        .map(|display| display.id())
}

/// The options of the window: 520 px wide, not resizable, centered on the monitor under the pointer, opaque, without focus when an
/// automated check asks.
fn window_options(texts: Texts, page: Page, no_focus: bool, cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(
        display_under_pointer(cx),
        size(px(WINDOW_WIDTH), px(window_height(page))),
        cx,
    );
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: None,
        is_resizable: false,
        is_minimizable: false,
        focus: !no_focus,
        window_background: WindowBackgroundAppearance::Opaque,
        titlebar: Some(TitlebarOptions {
            title: Some(texts.tr("Setup.WindowTitle").into()),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}

/// How the window was asked to run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunOptions {
    /// The updater started setup (`--update`): the progress page opens at once.
    pub update: bool,
    /// Open the window without taking the focus (`--no-focus`).
    pub no_focus: bool,
}

/// An error with every context it carries, outermost first (`outer: middle: inner`). Display alone prints only the outermost context,
/// so a renderer failure logged as `Creating DirectX renderer` lost its failing step and HRESULT (G-05-11b); the alternate form
/// prints the whole chain.
pub(crate) fn error_chain(error: &anyhow::Error) -> String {
    format!("{error:#}")
}

/// The adapter a window draws with: the device name and whether it is a software rasterizer. `None` where the platform gives no specs.
fn adapter_of(handle: AnyWindowHandle, cx: &mut App) -> Option<(String, bool)> {
    let specs = handle.update(cx, |_, window, _| window.gpu_specs()).ok().flatten()?;
    Some((specs.device_name, specs.is_software_emulated))
}

/// Runs the setup window until it closes and tells how the run ended ([`after_window`] decides what the process does then). The package is
/// checked before the window opens ([`first_page`]), so a build without a payload opens on the error page without any access to the
/// install folder.
pub fn run_window(host: Arc<dyn Host>, options: RunOptions) -> WindowEnd {
    let startup = first_page(options.update, host.as_ref());
    tracing::info!(page = %startup.state.page(), update = options.update, "setup window starts");
    let slot = TrackerSlot::default();
    let not_opened = Arc::new(AtomicBool::new(false));
    let slot_for_window = Arc::clone(&slot);
    let not_opened_by_task = Arc::clone(&not_opened);
    gpui_kit::application().with_assets(SetupAssets).run(move |cx| {
        gpui_kit::init(cx);
        let language = crate::i18n::apply_os_language(sucrose_platform::current().os_ui_language(), cx);
        let texts = Texts::new(language);
        install_theme(cx);
        // The window is the whole process: when it closes, the process ends.
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let page = startup.state.page();
        let window_options = window_options(texts, page, options.no_focus, cx);
        let task = gpui_kit::open_window(window_options, cx, move |window, cx| {
            let entity = cx
                .new(|cx| SetupWindow::with_tracker_slot(host, startup, texts, Actions::system(), slot_for_window, cx));
            let weak = entity.downgrade();
            window.on_window_should_close(cx, move |_, cx| {
                weak.update(cx, |setup, _| setup.may_close()).unwrap_or(true)
            });
            entity
        });
        let no_focus = options.no_focus;
        cx.spawn(async move |cx| match task.await {
            Ok((handle, _)) => {
                cx.update(|cx| {
                    if let Some((adapter, software)) = adapter_of(handle, cx) {
                        tracing::info!(adapter = %adapter, software, "setup window opened");
                    }
                });
                if !no_focus {
                    cx.update(|cx| cx.activate(true));
                }
            }
            Err(error) => {
                tracing::error!(error = %error_chain(&error), "cannot open the setup window");
                not_opened_by_task.store(true, AtomicOrdering::SeqCst);
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    if not_opened.load(AtomicOrdering::SeqCst) {
        return WindowEnd::NotOpened;
    }
    // A window that never began an install (the error page of a damaged package) has an empty tracker: nothing was closed.
    let tracker = slot
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .unwrap_or_default();
    WindowEnd::Closed(tracker)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering as Count},
    };

    use std::{cmp::Ordering, rc::Rc, sync::Arc};

    // Named imports, not `super::*`: the glob would bring GPUI's `test` macro in place of the standard `#[test]`.
    use super::pages::{ConsentPage, ErrorKind, ProgressPage, StartKind, StartPage};
    use super::{
        Actions, EXIT_FAILED, EXIT_OK, Host, Message, Page, PayloadFacts, QUIET_WAIT, RunTracker, SetupWindow, State,
        StopGate, TrackerSlot, UpdateEnd, WINDOW_WIDTH, WindowEnd, after_window, compare_versions, error_chain,
        error_page, finish_update, first_page, run_install_thread, run_silent, stage_percent, starts_swap,
        window_height,
    };
    use sucrose_update::package::PackageError;

    use crate::{
        consent::ConsentChoice,
        i18n::Texts,
        install::{InstallError, InstallReport, Stage},
        layout::Installed,
    };

    #[test]
    fn error_chain_names_every_context() {
        let error = anyhow::anyhow!("not enough memory (0x8007000E)")
            .context("Creating DirectX resources")
            .context("Creating DirectX renderer");
        let text = error_chain(&error);
        let outer = text.find("Creating DirectX renderer").expect("the outermost context");
        let middle = text.find("Creating DirectX resources").expect("the middle context");
        let inner = text
            .find("not enough memory (0x8007000E)")
            .expect("the cause with its HRESULT");
        assert!(outer < middle && middle < inner, "outermost first: {text}");
    }

    /// A host that records every call and answers what the test scripted.
    pub(crate) struct FakeHost {
        pub payload: Result<PayloadFacts, String>,
        pub installed: Installed,
        pub priority: bool,
        /// Whether the fake machine lacks the Visual C++ runtime (the start page notice).
        pub runtime_missing: bool,
        pub answered: bool,
        pub stages: Vec<Stage>,
        pub outcome: Mutex<Option<Result<InstallReport, InstallError>>>,
        pub stored: Mutex<Vec<ConsentChoice>>,
        /// What happened, in order: `enter:<stage>` when the install enters a stage, `work:<stage>` when it does the stage's work.
        pub events: Mutex<Vec<String>>,
        pub started: AtomicUsize,
        pub asked: AtomicUsize,
        pub installs: AtomicUsize,
        /// What the fake process list says: a process runs from the App folder.
        pub running: bool,
        /// The person presses Stop Setup right after the work of this stage.
        pub stop_after: Option<(Stage, Arc<StopGate>)>,
        /// How long the install works before it holds the setup lock or finds another setup holding it (the real one verifies its
        /// package and creates the root first).
        pub before_lock: Duration,
    }

    impl FakeHost {
        pub fn new(payload: Result<PayloadFacts, String>, installed: Installed) -> Self {
            Self {
                payload,
                installed,
                priority: false,
                runtime_missing: false,
                answered: false,
                stages: vec![Stage::Unpacking, Stage::Closing, Stage::Finishing, Stage::Shortcuts],
                outcome: Mutex::new(None),
                stored: Mutex::new(Vec::new()),
                events: Mutex::new(Vec::new()),
                started: AtomicUsize::new(0),
                asked: AtomicUsize::new(0),
                installs: AtomicUsize::new(0),
                running: false,
                stop_after: None,
                before_lock: Duration::ZERO,
            }
        }

        pub fn facts() -> PayloadFacts {
            PayloadFacts {
                version: "26.12.15.1".to_owned(),
                arch: "x64".to_owned(),
            }
        }

        pub fn ok(installed: Installed) -> Self {
            Self::new(Ok(Self::facts()), installed)
        }

        /// How many methods other than `payload` were asked.
        pub fn asked(&self) -> usize {
            self.asked.load(Count::SeqCst) + self.installs.load(Count::SeqCst)
        }
    }

    impl Host for FakeHost {
        fn payload(&self) -> Result<PayloadFacts, String> {
            self.payload.clone()
        }

        fn installed(&self) -> Installed {
            self.asked.fetch_add(1, Count::SeqCst);
            self.installed.clone()
        }

        fn classic_priority(&self) -> bool {
            self.asked.fetch_add(1, Count::SeqCst);
            self.priority
        }

        fn runtime_missing(&self) -> bool {
            self.asked.fetch_add(1, Count::SeqCst);
            self.runtime_missing
        }

        fn consent_answered(&self) -> bool {
            self.asked.fetch_add(1, Count::SeqCst);
            self.answered
        }

        fn install(&self, progress: &mut dyn FnMut(Stage)) -> Result<InstallReport, InstallError> {
            self.installs.fetch_add(1, Count::SeqCst);
            std::thread::sleep(self.before_lock);
            for stage in &self.stages {
                self.events.lock().expect("the events").push(format!("enter:{stage}"));
                progress(*stage);
                self.events.lock().expect("the events").push(format!("work:{stage}"));
                if let Some((at, gate)) = &self.stop_after
                    && at == stage
                {
                    gate.stop();
                }
            }
            self.outcome.lock().expect("the outcome").take().unwrap_or_else(|| {
                Ok(InstallReport {
                    version: "26.12.15.1".to_owned(),
                    replaced_previous: false,
                    warnings: Vec::new(),
                })
            })
        }

        fn store_consent(&self, choice: ConsentChoice) -> Result<(), String> {
            self.events.lock().expect("the events").push("store".to_owned());
            self.stored.lock().expect("the stored list").push(choice);
            Ok(())
        }

        fn start_sucrose(&self) -> Result<(), String> {
            self.started.fetch_add(1, Count::SeqCst);
            Ok(())
        }

        fn sucrose_running(&self) -> bool {
            self.asked.fetch_add(1, Count::SeqCst);
            self.running
        }
    }

    fn rust(version: &str) -> Installed {
        Installed::Rust {
            version: version.to_owned(),
        }
    }

    /// One of every `InstallError`, labelled with where the install ended.
    fn every_error() -> Vec<(InstallError, UpdateEnd)> {
        vec![
            (InstallError::MissingRequired("sucrose.exe"), UpdateEnd::BeforeSwap),
            (InstallError::Package(PackageError::NoTrailer), UpdateEnd::BeforeSwap),
            (
                InstallError::Io {
                    action: "cannot write".to_owned(),
                    source: std::io::Error::other("disk"),
                },
                UpdateEnd::BeforeSwap,
            ),
            (InstallError::Os("busy".to_owned()), UpdateEnd::BeforeSwap),
            (InstallError::StartupUnreadable("priority"), UpdateEnd::BeforeSwap),
            (InstallError::RuntimeRefused, UpdateEnd::BeforeSwap),
            (InstallError::RuntimeFailed("1603".to_owned()), UpdateEnd::BeforeSwap),
            (InstallError::AlreadyRunning, UpdateEnd::OtherSetup),
            (InstallError::RolledBack("x".to_owned()), UpdateEnd::AfterSwap),
            (InstallError::PermissionRefused, UpdateEnd::AfterSwap),
        ]
    }

    /// A host whose install ends with `error`.
    fn failing(error: InstallError, running: bool) -> FakeHost {
        let mut host = FakeHost::ok(rust("26.12.1.1"));
        host.running = running;
        *host.outcome.lock().expect("outcome") = Some(Err(error));
        host
    }

    #[test]
    fn an_update_that_fails_before_the_swap_starts_sucrose_again() {
        for (error, end) in every_error() {
            if end != UpdateEnd::BeforeSwap {
                continue;
            }
            let label = format!("{error:?}");
            let host = failing(error, false);
            assert_eq!(run_silent(&host, true), EXIT_FAILED, "{label}");
            assert_eq!(host.installs.load(Count::SeqCst), 1, "{label}");
            assert_eq!(
                host.started.load(Count::SeqCst),
                1,
                "{label}: Sucrose is started again once"
            );
        }
    }

    #[test]
    fn an_update_that_fails_before_the_swap_leaves_a_running_sucrose_alone() {
        for (error, end) in every_error() {
            if end != UpdateEnd::BeforeSwap {
                continue;
            }
            let label = format!("{error:?}");
            let host = failing(error, true);
            assert_eq!(run_silent(&host, true), EXIT_FAILED, "{label}");
            assert_eq!(
                host.started.load(Count::SeqCst),
                0,
                "{label}: a running service is left alone"
            );
        }
    }

    #[test]
    fn an_update_beside_another_setup_or_after_the_swap_starts_nothing() {
        for (error, end) in every_error() {
            if end == UpdateEnd::BeforeSwap {
                continue;
            }
            let label = format!("{error:?}");
            let host = failing(error, false);
            assert_eq!(run_silent(&host, true), EXIT_FAILED, "{label}");
            assert_eq!(host.started.load(Count::SeqCst), 0, "{label}");
        }
        // The end is decided from the error alone, for every variant.
        for (error, end) in every_error() {
            assert_eq!(UpdateEnd::of(&Err(error)), end);
        }
    }

    #[test]
    fn a_finished_update_exits_ok_and_starts_nothing_more() {
        let host = FakeHost::ok(rust("26.12.1.1"));
        assert_eq!(run_silent(&host, true), EXIT_OK);
        assert_eq!(host.installs.load(Count::SeqCst), 1);
        assert_eq!(host.started.load(Count::SeqCst), 0);
        assert_eq!(finish_update(&host, UpdateEnd::Installed), EXIT_OK);
        assert_eq!(host.started.load(Count::SeqCst), 0);
    }

    #[test]
    fn a_failed_silent_install_that_is_no_update_starts_nothing() {
        for (error, _) in every_error() {
            let label = format!("{error:?}");
            let host = failing(error, false);
            assert_eq!(run_silent(&host, false), EXIT_FAILED, "{label}");
            assert_eq!(host.started.load(Count::SeqCst), 0, "{label}");
        }
        let host = FakeHost::ok(Installed::None);
        assert_eq!(run_silent(&host, false), EXIT_OK);
    }

    use std::time::{Duration, Instant};

    /// Runs the install thread of `host` on a thread of its own (a stopped one parks for good, like in the real process).
    fn spawn_install(host: &Arc<FakeHost>, gate: &Arc<StopGate>, tracker: &Arc<RunTracker>) {
        let (host, gate, tracker) = (Arc::clone(host), Arc::clone(gate), Arc::clone(tracker));
        std::thread::spawn(move || {
            let (sender, _receiver) = async_channel::unbounded::<Message>();
            run_install_thread(host.as_ref(), &gate, None, &sender, &tracker);
        });
    }

    /// Waits until the install thread parked; the stage it parked at.
    fn wait_parked(tracker: &RunTracker) -> Stage {
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            if let Some(stage) = tracker.parked_at() {
                return stage;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the install thread never parked");
    }

    fn events(host: &FakeHost) -> Vec<String> {
        host.events.lock().expect("events").clone()
    }

    #[test]
    fn a_window_that_cannot_open_installs_an_update_without_it() {
        // The fallback installed the update: 0, and nothing is started.
        let host = FakeHost::ok(rust("26.12.1.1"));
        assert_eq!(after_window(&host, WindowEnd::NotOpened, true), EXIT_OK);
        assert_eq!(host.installs.load(Count::SeqCst), 1);
        assert_eq!(host.started.load(Count::SeqCst), 0);
        // The fallback failed too: 1, and Sucrose is started again once.
        let host = failing(InstallError::Package(PackageError::NoTrailer), false);
        assert_eq!(after_window(&host, WindowEnd::NotOpened, true), EXIT_FAILED);
        assert_eq!(host.installs.load(Count::SeqCst), 1);
        assert_eq!(host.started.load(Count::SeqCst), 1);
        // No update: nothing was installed and nothing runs.
        let host = FakeHost::ok(Installed::None);
        assert_eq!(after_window(&host, WindowEnd::NotOpened, false), EXIT_FAILED);
        assert_eq!(host.installs.load(Count::SeqCst), 0);
        assert_eq!(host.started.load(Count::SeqCst), 0);
    }

    #[test]
    fn a_stop_before_closing_parks_without_closing_sucrose() {
        for running in [true, false] {
            let mut host = FakeHost::ok(rust("26.12.1.1"));
            host.running = running;
            host.stages = vec![Stage::Unpacking, Stage::Closing, Stage::Finishing];
            let host = Arc::new(host);
            let (gate, tracker) = (Arc::new(StopGate::new()), Arc::new(RunTracker::default()));
            assert!(gate.stop());
            spawn_install(&host, &gate, &tracker);
            assert_eq!(wait_parked(&tracker), Stage::Closing);
            let events = events(&host);
            assert!(events.contains(&"enter:closing".to_owned()), "{events:?}");
            assert!(
                !events.contains(&"work:closing".to_owned()),
                "nothing was closed: {events:?}"
            );
            assert_eq!(tracker.wait_quiet(QUIET_WAIT), UpdateEnd::BeforeSwap);
            let code = after_window(host.as_ref(), WindowEnd::Closed(Arc::clone(&tracker)), true);
            assert_eq!(code, EXIT_FAILED);
            assert_eq!(
                host.started.load(Count::SeqCst),
                usize::from(!running),
                "Sucrose is started only when none runs (running={running})"
            );
        }
    }

    #[test]
    fn a_stop_after_closing_brings_sucrose_back() {
        let gate = Arc::new(StopGate::new());
        let mut host = FakeHost::ok(rust("26.12.1.1"));
        host.stages = vec![Stage::Unpacking, Stage::Closing, Stage::Finishing];
        host.stop_after = Some((Stage::Closing, Arc::clone(&gate)));
        let host = Arc::new(host);
        let tracker = Arc::new(RunTracker::default());
        spawn_install(&host, &gate, &tracker);
        assert_eq!(
            wait_parked(&tracker),
            Stage::Finishing,
            "the first swap stage parks as before"
        );
        let events = events(&host);
        assert!(
            events.contains(&"work:closing".to_owned()),
            "Sucrose was closed: {events:?}"
        );
        assert!(!events.contains(&"work:finishing".to_owned()), "no swap: {events:?}");
        assert_eq!(tracker.wait_quiet(QUIET_WAIT), UpdateEnd::BeforeSwap);
        let code = after_window(host.as_ref(), WindowEnd::Closed(tracker), true);
        assert_eq!(code, EXIT_FAILED);
        assert_eq!(host.started.load(Count::SeqCst), 1, "Sucrose is started again once");
    }

    #[test]
    fn a_closed_error_page_after_a_failed_update_brings_sucrose_back() {
        let run = |host: &FakeHost, update: bool| {
            let (gate, tracker) = (StopGate::new(), Arc::new(RunTracker::default()));
            let (sender, _receiver) = async_channel::unbounded::<Message>();
            run_install_thread(host, &gate, None, &sender, &tracker);
            after_window(host, WindowEnd::Closed(tracker), update)
        };
        let host = failing(InstallError::Package(PackageError::NoTrailer), false);
        assert_eq!(run(&host, true), EXIT_FAILED);
        assert_eq!(host.started.load(Count::SeqCst), 1);
        // A successful update exits 0 and starts nothing.
        let host = FakeHost::ok(rust("26.12.1.1"));
        assert_eq!(run(&host, true), EXIT_OK);
        assert_eq!(host.started.load(Count::SeqCst), 0);
        // A person who closes a window that is no update keeps exit code 0.
        let host = failing(InstallError::Package(PackageError::NoTrailer), false);
        assert_eq!(run(&host, false), EXIT_OK);
        assert_eq!(host.started.load(Count::SeqCst), 0);
        // A window that never began an install (a damaged package) is before the swap too.
        let host = FakeHost::ok(rust("26.12.1.1"));
        let end = WindowEnd::Closed(Arc::new(RunTracker::default()));
        assert_eq!(after_window(&host, end, true), EXIT_FAILED);
        assert_eq!(host.started.load(Count::SeqCst), 1);
    }

    #[test]
    fn the_tracker_waits_only_inside_the_closing_stage_or_later() {
        let short = Duration::from_millis(20);
        let tracker = RunTracker::default();
        assert_eq!(tracker.wait_quiet(short), UpdateEnd::BeforeSwap, "no install began");
        tracker.enter(Stage::Checking);
        assert_eq!(
            tracker.wait_quiet(short),
            UpdateEnd::BeforeSwap,
            "nothing was closed yet"
        );
        tracker.enter(Stage::Closing);
        assert_eq!(
            tracker.wait_quiet(short),
            UpdateEnd::BeforeSwap,
            "a timeout inside Closing"
        );
        tracker.enter(Stage::Finishing);
        assert_eq!(
            tracker.wait_quiet(short),
            UpdateEnd::AfterSwap,
            "a timeout inside the swap"
        );
        tracker.finish(UpdateEnd::Installed);
        assert_eq!(tracker.wait_quiet(short), UpdateEnd::Installed);
    }

    #[test]
    fn a_stop_before_the_lock_keeps_the_rule_for_every_other_end() {
        for running in [false, true] {
            // The lock is this setup's: it reports its stages, and the stopped gate parks it at Closing.
            let mut host = FakeHost::ok(rust("26.12.1.1"));
            host.running = running;
            host.stages = vec![Stage::Unpacking, Stage::Closing, Stage::Finishing];
            host.before_lock = Duration::from_millis(50);
            let host = Arc::new(host);
            let (gate, tracker) = (Arc::new(StopGate::new()), Arc::new(RunTracker::default()));
            tracker.launch();
            assert!(gate.stop());
            spawn_install(&host, &gate, &tracker);
            let code = after_window(host.as_ref(), WindowEnd::Closed(Arc::clone(&tracker)), true);
            assert_eq!(code, EXIT_FAILED, "the lock is this setup's (running={running})");
            assert_eq!(
                host.started.load(Count::SeqCst),
                usize::from(!running),
                "the lock is this setup's, Sucrose is started only when none runs (running={running})"
            );
            assert_eq!(wait_parked(&tracker), Stage::Closing, "running={running}");
            let events = events(&host);
            assert!(events.contains(&"enter:closing".to_owned()), "{events:?}");
            assert!(
                !events.contains(&"work:closing".to_owned()),
                "nothing was closed: {events:?}"
            );

            // Every error that ends before the swap, before any stage.
            for (error, end) in every_error() {
                if end != UpdateEnd::BeforeSwap {
                    continue;
                }
                let label = format!("{error:?} (running={running})");
                let mut host = failing(error, running);
                host.stages = Vec::new();
                host.before_lock = Duration::from_millis(50);
                let host = Arc::new(host);
                let (gate, tracker) = (Arc::new(StopGate::new()), Arc::new(RunTracker::default()));
                tracker.launch();
                assert!(gate.stop());
                spawn_install(&host, &gate, &tracker);
                let code = after_window(host.as_ref(), WindowEnd::Closed(tracker), true);
                assert_eq!(code, EXIT_FAILED, "{label}");
                assert_eq!(
                    host.started.load(Count::SeqCst),
                    usize::from(!running),
                    "{label}: Sucrose is started only when none runs"
                );
            }
        }
    }

    #[test]
    fn a_launched_install_is_waited_for_until_it_decides_the_lock() {
        let long = Duration::from_secs(5);
        let tracker = RunTracker::default();
        assert!(!tracker.launched());
        let begun = Instant::now();
        assert_eq!(tracker.wait_quiet(long), UpdateEnd::BeforeSwap, "no install launched");
        assert!(
            begun.elapsed() < Duration::from_secs(1),
            "no install launched is decided at once"
        );

        let tracker = RunTracker::default();
        tracker.launch();
        assert!(tracker.launched());
        let begun = Instant::now();
        assert_eq!(
            tracker.wait_quiet(Duration::from_millis(50)),
            UpdateEnd::BeforeSwap,
            "a thread that never ran: nothing was closed"
        );
        assert!(
            begun.elapsed() >= Duration::from_millis(50),
            "a launched install with no stage is waited for"
        );

        let tracker = RunTracker::default();
        tracker.launch();
        tracker.enter(Stage::Unpacking);
        let begun = Instant::now();
        assert_eq!(
            tracker.wait_quiet(long),
            UpdateEnd::BeforeSwap,
            "the first stage: the lock is held"
        );
        assert!(
            begun.elapsed() < Duration::from_secs(1),
            "a first stage is decided at once"
        );

        let tracker = RunTracker::default();
        tracker.launch();
        tracker.finish(UpdateEnd::OtherSetup);
        let begun = Instant::now();
        assert_eq!(
            tracker.wait_quiet(long),
            UpdateEnd::OtherSetup,
            "another setup owns the install"
        );
        assert!(begun.elapsed() < Duration::from_secs(1), "an end is decided at once");
    }

    #[test]
    fn a_missing_payload_opens_the_error_page_before_any_install_is_detected() {
        for installed in [Installed::None, Installed::Classic, rust("26.12.1.1"), Installed::Both] {
            let host = FakeHost::new(Err("no trailer".to_owned()), installed);
            for update in [false, true] {
                let startup = first_page(update, &host);
                let State::Error(page) = startup.state else {
                    panic!("the first page is Error, got {:?}", startup.state.page());
                };
                assert_eq!(page.kind, ErrorKind::Damaged);
                assert_eq!(page.details, "no trailer");
                assert_eq!(startup.facts, PayloadFacts::own(), "this setup's own version stands in");
                assert_eq!(
                    host.asked(),
                    0,
                    "nothing is detected, asked or installed (so the lock is never taken)"
                );
            }
        }
    }

    #[test]
    fn the_start_page_names_the_classic_and_the_older_rust_install() {
        let host = FakeHost::ok(Installed::Classic);
        let State::Start(page) = first_page(false, &host).state else {
            panic!("a classic install opens on the start page");
        };
        assert_eq!(
            page,
            StartPage {
                kind: StartKind::Classic {
                    version: "26.12.15.1".to_owned()
                },
                permission_notice: false,
                runtime_notice: false
            }
        );
        // Both the classic app and a Rust install: still the classic variant.
        let both = FakeHost::ok(Installed::Both);
        assert!(matches!(
            first_page(false, &both).state,
            State::Start(StartPage {
                kind: StartKind::Classic { .. },
                ..
            })
        ));

        let mut with_priority = FakeHost::ok(Installed::Classic);
        with_priority.priority = true;
        let State::Start(page) = first_page(false, &with_priority).state else {
            panic!("start page");
        };
        assert!(
            page.permission_notice,
            "a classic Priority entry shows the permission notice"
        );

        let older = FakeHost::ok(rust("26.12.1.1"));
        let State::Start(page) = first_page(false, &older).state else {
            panic!("an older Rust install opens on the start page");
        };
        assert_eq!(
            page.kind,
            StartKind::Older {
                old: "26.12.1.1".to_owned(),
                new: "26.12.15.1".to_owned()
            }
        );
        assert!(!page.permission_notice);

        let same = FakeHost::ok(rust("26.12.15.1"));
        let State::Start(page) = first_page(false, &same).state else {
            panic!("the same version opens on the start page");
        };
        assert_eq!(
            page.kind,
            StartKind::Same {
                version: "26.12.15.1".to_owned()
            }
        );
    }

    #[test]
    fn an_answered_consent_skips_the_consent_page() {
        let mut host = FakeHost::ok(Installed::None);
        let startup = first_page(false, &host);
        assert_eq!(
            startup.state,
            State::Consent(ConsentPage::default()),
            "a first install asks"
        );
        assert_eq!(startup.facts, FakeHost::facts());
        host.answered = true;
        assert_eq!(
            first_page(false, &host).state,
            State::Progress(ProgressPage::new(false)),
            "an answered question is not asked again"
        );
    }

    #[test]
    fn an_update_from_the_updater_opens_on_the_progress_page() {
        for installed in [rust("26.12.1.1"), Installed::Classic, Installed::None] {
            let host = FakeHost::ok(installed);
            let startup = first_page(true, &host);
            assert_eq!(startup.state, State::Progress(ProgressPage::new(true)));
            assert_eq!(
                host.asked(),
                0,
                "an update asks nothing and shows no start or consent page"
            );
        }
    }

    #[test]
    fn stop_setup_is_offered_only_before_the_swap() {
        assert!(ProgressPage::new(false).offers_stop());
        for stage in [
            Stage::Unpacking,
            Stage::Checking,
            Stage::InstallingRuntime,
            Stage::Closing,
        ] {
            assert!(!starts_swap(stage), "{stage} is before the swap");
        }
        for stage in [
            Stage::ReplacingClassic,
            Stage::Finishing,
            Stage::MovingStartup,
            Stage::Shortcuts,
        ] {
            assert!(starts_swap(stage), "{stage} is part of the swap");
        }
        // The gate: stop first, the swap never starts.
        let gate = StopGate::new();
        assert!(gate.stop());
        assert!(!gate.commit(), "a stopped setup does not swap");
        assert!(!gate.committed());
        // The swap first, the stop is ignored.
        let gate = StopGate::new();
        assert!(gate.commit());
        assert!(gate.committed());
        assert!(!gate.stop(), "closing after the swap began is ignored");
        assert!(gate.commit(), "later swap stages go on");
        // Percent grows with the stages in the order install_locked runs them.
        let order = [
            Stage::Unpacking,
            Stage::Checking,
            Stage::InstallingRuntime,
            Stage::Closing,
            Stage::ReplacingClassic,
            Stage::Finishing,
            Stage::MovingStartup,
            Stage::Shortcuts,
        ];
        assert!(
            order
                .windows(2)
                .all(|pair| stage_percent(pair[0]) < stage_percent(pair[1]))
        );
    }

    #[test]
    fn the_error_page_names_already_running_and_an_unreadable_startup_entry() {
        let facts = FakeHost::facts();
        let page = error_page(&InstallError::AlreadyRunning, &facts);
        assert_eq!(page.kind, ErrorKind::AlreadyRunning);
        assert_eq!(
            (page.version.as_str(), page.architecture.as_str()),
            ("26.12.15.1", "x64")
        );
        let page = error_page(&InstallError::StartupUnreadable("priority"), &facts);
        assert_eq!(page.kind, ErrorKind::StartupUnreadable);
        assert!(
            page.details.contains("priority"),
            "the entry goes into the copied details: {:?}",
            page.details
        );
        assert_eq!(
            error_page(&InstallError::PermissionRefused, &facts).kind,
            ErrorKind::PermissionRefused
        );
        assert_eq!(
            error_page(&InstallError::MissingRequired("sucrose.exe"), &facts).kind,
            ErrorKind::Incomplete
        );
        assert_eq!(
            error_page(&InstallError::Os("busy".to_owned()), &facts).kind,
            ErrorKind::Processes
        );
        assert_eq!(
            error_page(&InstallError::RolledBack("x".to_owned()), &facts).kind,
            ErrorKind::RolledBack
        );
        let io = InstallError::Io {
            action: "cannot write".to_owned(),
            source: std::io::Error::other("disk"),
        };
        let page = error_page(&io, &facts);
        assert_eq!(page.kind, ErrorKind::Files);
        assert!(page.details.contains("cannot write"), "{:?}", page.details);
    }

    #[test]
    fn the_runtime_stage_has_its_line_and_its_error() {
        use crate::i18n::{tr_in, tr_with_in};

        assert_eq!(
            tr_in("en", super::pages::stage_key(Stage::InstallingRuntime)),
            "Installing the Microsoft Visual C++ Runtime…"
        );
        assert!(
            stage_percent(Stage::Checking) < stage_percent(Stage::InstallingRuntime)
                && stage_percent(Stage::InstallingRuntime) < stage_percent(Stage::Closing),
            "the line sits between the check and the close"
        );
        assert!(
            !starts_swap(Stage::InstallingRuntime),
            "Stop Setup still works while the runtime installs"
        );

        // The notice shows only when the fake runtime check says missing, for each kind of start page.
        assert_eq!(
            tr_in("en", "Setup.Start.RuntimeNotice"),
            "Windows will ask for permission once, to install the Microsoft Visual C++ Runtime Sucrose needs."
        );
        for installed in [
            Installed::Classic,
            Installed::Both,
            rust("26.12.1.1"),
            rust("26.12.15.1"),
        ] {
            for missing in [false, true] {
                let mut host = FakeHost::ok(installed.clone());
                host.runtime_missing = missing;
                let State::Start(page) = first_page(false, &host).state else {
                    panic!("an existing install opens on the start page");
                };
                assert_eq!(page.runtime_notice, missing, "{installed:?} missing={missing}");
            }
        }
        // A first install and an update from the updater open no start page, so nothing asks the runtime there.
        let mut host = FakeHost::ok(Installed::None);
        host.runtime_missing = true;
        assert_eq!(first_page(false, &host).state, State::Consent(ConsentPage::default()));
        let mut host = FakeHost::ok(rust("26.12.1.1"));
        host.runtime_missing = true;
        assert_eq!(first_page(true, &host).state, State::Progress(ProgressPage::new(true)));
        assert_eq!(host.asked(), 0);

        // The two errors of the stage have their own kind and text; the failed one names its reason.
        let facts = FakeHost::facts();
        let page = error_page(&InstallError::RuntimeRefused, &facts);
        assert_eq!(page.kind, ErrorKind::RuntimeRefused);
        assert_eq!(
            tr_in("en", page.kind.key()),
            "Windows did not allow the Microsoft Visual C++ Runtime to be installed."
        );
        let page = error_page(
            &InstallError::RuntimeFailed("the installer ended with exit code 1603".to_owned()),
            &facts,
        );
        assert_eq!(page.kind, ErrorKind::RuntimeFailed);
        assert_eq!(page.details, "the installer ended with exit code 1603");
        assert_eq!(
            tr_with_in("en", page.kind.key(), &[("reason", &page.details)], false),
            "The Microsoft Visual C++ Runtime could not be installed: the installer ended with exit code 1603"
        );
    }

    #[gpui_kit::test]
    fn the_start_page_shows_the_runtime_notice_below_the_priority_notice(cx: &mut TestAppContext) {
        let mut host = FakeHost::ok(Installed::Classic);
        host.priority = true;
        host.runtime_missing = true;
        let host = Arc::new(host);
        let (_entity, window, _calls) = drawn("EN", &host, false, true, cx);
        let permission = window.debug_bounds("setup-permission").expect("the Priority notice");
        let runtime = window.debug_bounds("setup-runtime").expect("the runtime notice");
        assert!(
            runtime.origin.y >= permission.origin.y + permission.size.height,
            "the runtime notice is below"
        );

        let mut host = FakeHost::ok(rust("26.12.1.1"));
        host.runtime_missing = false;
        let host = Arc::new(host);
        let (_entity, window, _calls) = drawn("EN", &host, false, true, cx);
        assert!(
            window.debug_bounds("setup-runtime").is_none(),
            "no notice while the runtime is there"
        );
    }

    #[test]
    fn versions_compare_number_by_number() {
        assert_eq!(compare_versions("26.12.15.1", "26.12.15.1"), Ordering::Equal);
        assert_eq!(
            compare_versions("26.12.2.1", "26.12.15.1"),
            Ordering::Less,
            "2 is less than 15"
        );
        assert_eq!(compare_versions("26.12.15.1", "26.12.15"), Ordering::Greater);
        assert_eq!(compare_versions("27.1.1.1", "26.12.15.1"), Ordering::Greater);
        assert_eq!(compare_versions("x", "0"), Ordering::Equal, "text counts as 0");
    }

    // -----------------------------------------------------------------------------------------------------------------------------
    // The window, drawn on GPUI's test platform (no real window opens)
    // -----------------------------------------------------------------------------------------------------------------------------

    use std::cell::RefCell;

    use gpui_kit::{
        Bounds, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, PlatformInput, Point,
        TestAppContext, VisualTestContext, px, size,
    };
    use sucrose_core::language::Language;

    /// What the window asked its surroundings to do.
    #[derive(Default)]
    struct Calls {
        copied: Vec<String>,
    }

    /// Actions that record: the clipboard is a list, and the install runs at once on the calling thread (`inline`) or never (a window
    /// that stays on its progress page).
    fn recording(inline: bool) -> (Actions, Rc<RefCell<Calls>>) {
        let calls = Rc::new(RefCell::new(Calls::default()));
        let copied = Rc::clone(&calls);
        let actions = Actions {
            copy: Rc::new(move |text, _| copied.borrow_mut().copied.push(text)),
            spawn: Rc::new(move |job| {
                if inline {
                    job();
                }
            }),
        };
        (actions, calls)
    }

    fn settle(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
    }

    /// The window of `host` in the language of `code`, drawn.
    fn drawn<'a>(
        code: &str,
        host: &Arc<FakeHost>,
        update: bool,
        inline: bool,
        cx: &'a mut TestAppContext,
    ) -> (Entity<SetupWindow>, &'a mut VisualTestContext, Rc<RefCell<Calls>>) {
        cx.update(gpui_kit::init);
        let language = Language::from_code(code).expect("one of the 25 languages");
        cx.update(|cx| crate::i18n::apply_direction(language, cx));
        let startup = first_page(update, host.as_ref());
        let page = startup.state.page();
        let (actions, calls) = recording(inline);
        let shared: Arc<dyn Host> = host.clone();
        let (entity, window) =
            cx.add_window_view(move |_, cx| SetupWindow::new(shared, startup, Texts::new(language), actions, cx));
        window.simulate_resize(size(px(WINDOW_WIDTH), px(window_height(page))));
        settle(window);
        (entity, window, calls)
    }

    fn page_of(entity: &Entity<SetupWindow>, window: &VisualTestContext) -> Page {
        entity.read_with(window, |setup, _| setup.state().page())
    }

    #[gpui_kit::test]
    fn a_stop_before_the_lock_starts_nothing_beside_another_setup(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let language = Language::from_code("EN").expect("one of the 25 languages");
        cx.update(|cx| crate::i18n::apply_direction(language, cx));
        // Another setup holds Setup.lock: the install works before it finds that out and ends without reporting any stage.
        let mut host = FakeHost::ok(rust("26.12.1.1"));
        host.stages = Vec::new();
        host.before_lock = Duration::from_millis(500);
        host.running = false;
        *host.outcome.lock().expect("outcome") = Some(Err(InstallError::AlreadyRunning));
        let host = Arc::new(host);
        let startup = first_page(true, host.as_ref());
        let slot = TrackerSlot::default();
        let actions = Actions {
            copy: Rc::new(|_, _| {}),
            spawn: Rc::new(|job| {
                std::thread::spawn(job);
            }),
        };
        let shared: Arc<dyn Host> = host.clone();
        let window_slot = Arc::clone(&slot);
        let (entity, window) = cx.add_window_view(move |_, cx| {
            SetupWindow::with_tracker_slot(shared, startup, Texts::new(language), actions, window_slot, cx)
        });
        assert!(
            entity.read_with(window, |setup, _| setup.may_close()),
            "the close mark before the swap stops setup"
        );
        let tracker = slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .expect("the window began an install");
        // Nobody listens to the install any more (the window is closing): its last message wakes no GPUI task, which the test scheduler
        // would reject from another thread.
        entity.update(window, |setup, _| setup.run = None);
        window.run_until_parked();
        assert_eq!(
            after_window(host.as_ref(), WindowEnd::Closed(tracker), true),
            EXIT_FAILED
        );
        assert_eq!(
            host.started.load(Count::SeqCst),
            0,
            "another setup owns the install, nothing is started"
        );
        assert_eq!(host.installs.load(Count::SeqCst), 1);
    }

    fn answered(installed: Installed) -> FakeHost {
        let mut host = FakeHost::ok(installed);
        host.answered = true;
        host
    }

    #[gpui_kit::test]
    fn the_window_launches_its_install_before_the_thread_runs(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let language = Language::from_code("EN").expect("one of the 25 languages");
        cx.update(|cx| crate::i18n::apply_direction(language, cx));
        // An --update window begins its install at once; the job never runs, so the tracker has not seen the thread.
        let host = Arc::new(FakeHost::ok(rust("26.12.1.1")));
        let startup = first_page(true, host.as_ref());
        let slot = TrackerSlot::default();
        let (actions, _calls) = recording(false);
        let shared: Arc<dyn Host> = host.clone();
        let window_slot = Arc::clone(&slot);
        let (_entity, _window) = cx.add_window_view(move |_, cx| {
            SetupWindow::with_tracker_slot(shared, startup, Texts::new(language), actions, window_slot, cx)
        });
        let tracker = slot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .expect("the window began an install");
        assert!(tracker.launched(), "launched before the thread runs");

        // A damaged package opens the error page: no install begins and the slot stays empty.
        let host = Arc::new(FakeHost::new(Err("no trailer".to_owned()), rust("26.12.1.1")));
        let startup = first_page(true, host.as_ref());
        let slot = TrackerSlot::default();
        let (actions, _calls) = recording(false);
        let shared: Arc<dyn Host> = host.clone();
        let window_slot = Arc::clone(&slot);
        let (_entity, _window) = cx.add_window_view(move |_, cx| {
            SetupWindow::with_tracker_slot(shared, startup, Texts::new(language), actions, window_slot, cx)
        });
        assert!(
            slot.lock().unwrap_or_else(PoisonError::into_inner).is_none(),
            "no install began on the error page"
        );
    }

    #[gpui_kit::test]
    fn a_first_install_opens_on_the_consent_page_then_the_progress_page(cx: &mut TestAppContext) {
        let host = Arc::new(FakeHost::ok(Installed::None));
        let (entity, window, _calls) = drawn("EN", &host, false, true, cx);
        assert_eq!(page_of(&entity, window), Page::Consent);
        assert_eq!(host.installs.load(Count::SeqCst), 0, "nothing runs before Continue");
        entity.update(window, |setup, cx| setup.toggle_error_reporting(true, cx));
        entity.update(window, |setup, cx| setup.continue_from_consent(cx));
        assert_eq!(
            page_of(&entity, window),
            Page::Progress,
            "Continue opens the progress page"
        );
        settle(window);
        assert_eq!(page_of(&entity, window), Page::Done, "the install reported its end");
        assert_eq!(host.installs.load(Count::SeqCst), 1);
        assert_eq!(
            *host.stored.lock().expect("stored"),
            [ConsentChoice {
                error_reporting: true,
                usage_statistics: false
            }],
            "the choice is stored once"
        );
        // The choice is stored after the processes are stopped (the Closing work) and before the swap does its work.
        let events = host.events.lock().expect("events").clone();
        let at = |name: &str| {
            events
                .iter()
                .position(|event| event == name)
                .unwrap_or_else(|| panic!("{name} in {events:?}"))
        };
        assert!(at("work:closing") < at("store"), "{events:?}");
        assert!(
            at("enter:finishing") < at("store") && at("store") < at("work:finishing"),
            "{events:?}"
        );
    }

    #[gpui_kit::test]
    fn the_consent_page_shows_the_policy_and_both_switches_off(cx: &mut TestAppContext) {
        let host = Arc::new(FakeHost::ok(Installed::None));
        let (entity, window, _calls) = drawn("EN", &host, false, false, cx);
        assert_eq!(page_of(&entity, window), Page::Consent);
        for selector in [
            "setup-policy",
            "consent-report",
            "consent-statistics",
            "setup-primary",
            "setup-close",
            "setup-logo",
        ] {
            assert!(
                window.debug_bounds(selector).is_some(),
                "the consent page has {selector}"
            );
        }
        assert_eq!(
            entity.read_with(window, |setup, _| setup.state().clone()),
            State::Consent(ConsentPage {
                error_reporting: false,
                usage_statistics: false
            }),
            "both switches start off"
        );
        assert!(
            entity.read_with(window, |setup, _| setup
                .policy
                .starts_with("This section applies to the new Sucrose app.")),
            "the panel holds the new-app section of the policy"
        );
        assert_eq!(
            crate::i18n::tr_in("en", "Setup.Consent.ReportData"),
            "Automatic Error Reporting"
        );
        assert_eq!(
            crate::i18n::tr_in("en", "Setup.Consent.StatisticsData"),
            "Share Usage Statistics"
        );
        // The switches are the only way to an answer: Continue keeps them as shown.
        entity.update(window, |setup, cx| setup.toggle_usage_statistics(true, cx));
        assert_eq!(
            entity.read_with(window, |setup, _| setup.state().clone()),
            State::Consent(ConsentPage {
                error_reporting: false,
                usage_statistics: true
            })
        );
    }

    #[gpui_kit::test]
    fn an_answered_consent_opens_on_the_progress_page_in_the_window(cx: &mut TestAppContext) {
        let host = Arc::new(answered(Installed::None));
        let (entity, window, _calls) = drawn("EN", &host, false, true, cx);
        assert_eq!(
            page_of(&entity, window),
            Page::Done,
            "no consent page: the install ran at once"
        );
        assert!(
            host.stored.lock().expect("stored").is_empty(),
            "nothing is stored when nothing was asked"
        );
    }

    #[gpui_kit::test]
    fn the_start_page_leads_to_the_consent_page_or_the_install(cx: &mut TestAppContext) {
        let host = Arc::new(FakeHost::ok(Installed::Classic));
        let (entity, window, _calls) = drawn("EN", &host, false, true, cx);
        assert_eq!(page_of(&entity, window), Page::Start);
        entity.update(window, |setup, cx| setup.continue_from_start(cx));
        assert_eq!(
            page_of(&entity, window),
            Page::Consent,
            "an open question is asked first"
        );

        let host = Arc::new(answered(Installed::Classic));
        let (entity, window, _calls) = drawn("EN", &host, false, true, cx);
        entity.update(window, |setup, cx| setup.continue_from_start(cx));
        settle(window);
        assert_eq!(page_of(&entity, window), Page::Done);
        assert_eq!(host.installs.load(Count::SeqCst), 1);
    }

    #[gpui_kit::test]
    fn the_error_page_offers_try_again_copy_and_close_and_names_permission_refused(cx: &mut TestAppContext) {
        let host = Arc::new(answered(Installed::None));
        *host.outcome.lock().expect("outcome") = Some(Err(InstallError::PermissionRefused));
        let (entity, window, calls) = drawn("EN", &host, false, true, cx);
        assert_eq!(page_of(&entity, window), Page::Error);
        for selector in ["setup-primary", "setup-copy", "setup-close"] {
            assert!(window.debug_bounds(selector).is_some(), "the error page has {selector}");
        }
        assert_eq!(
            crate::i18n::tr_in("en", ErrorKind::PermissionRefused.key()),
            "Setup needs permission to remove the classic Sucrose from a Windows sign-in setting. Allow the Windows prompt and try again."
        );
        assert_eq!(
            crate::i18n::tr_in("en", "Setup.Error.Title"),
            "Sucrose couldn't be installed."
        );
        entity.update(window, |setup, cx| setup.copy_error(cx));
        let copied = calls.borrow().copied.clone();
        assert_eq!(copied.len(), 1);
        for part in ["26.12.15.1", "x64", "Allow the Windows prompt and try again."] {
            assert!(copied[0].contains(part), "{part} is copied: {:?}", copied[0]);
        }
        // Try Again runs the install from the beginning.
        entity.update(window, |setup, cx| setup.try_again(cx));
        settle(window);
        assert_eq!(page_of(&entity, window), Page::Done);
        assert_eq!(host.installs.load(Count::SeqCst), 2);
    }

    #[gpui_kit::test]
    fn the_done_page_starts_sucrose(cx: &mut TestAppContext) {
        let host = Arc::new(answered(Installed::None));
        let (entity, window, _calls) = drawn("EN", &host, false, true, cx);
        assert_eq!(page_of(&entity, window), Page::Done);
        for selector in ["setup-primary", "setup-close"] {
            assert!(window.debug_bounds(selector).is_some(), "the done page has {selector}");
        }
        assert_eq!(host.started.load(Count::SeqCst), 0);
        entity.update_in(window, |setup, window, _| setup.start_sucrose(window));
        assert_eq!(
            host.started.load(Count::SeqCst),
            1,
            "Start Sucrose starts the program once"
        );
    }

    #[gpui_kit::test]
    fn stop_setup_and_the_close_mark_work_only_before_the_swap(cx: &mut TestAppContext) {
        let host = Arc::new(answered(Installed::None));
        let (entity, window, _calls) = drawn("EN", &host, false, false, cx);
        assert_eq!(
            page_of(&entity, window),
            Page::Progress,
            "the install was never started by this window"
        );
        assert!(
            window.debug_bounds("setup-stop").is_some(),
            "Stop Setup is offered before the swap"
        );
        assert!(window.debug_bounds("setup-almost").is_none());
        // The swap starts: Stop Setup is replaced by the muted line, and the close mark is ignored.
        entity.update(window, |setup, cx| {
            setup.on_message(Message::Stage(Stage::Finishing), cx)
        });
        settle(window);
        assert_eq!(
            entity.read_with(window, |setup, _| setup.state().clone()),
            State::Progress(ProgressPage {
                updating: false,
                stage: Some(Stage::Finishing),
                percent: stage_percent(Stage::Finishing),
                swap_started: true
            })
        );
        assert!(
            window.debug_bounds("setup-stop").is_none(),
            "no Stop Setup after the swap began"
        );
        assert!(
            window.debug_bounds("setup-almost").is_some(),
            "Almost done is shown instead"
        );
        let committed = entity.read_with(window, |setup, _| setup.gate().commit());
        assert!(committed);
        assert!(
            !entity.read_with(window, |setup, _| setup.may_close()),
            "closing after the swap is ignored"
        );

        // Before the swap the close mark stops setup, and the swap never starts afterwards.
        let (entity, window, _calls) = drawn("EN", &host, false, false, cx);
        assert!(
            entity.read_with(window, |setup, _| setup.may_close()),
            "closing before the swap stops setup"
        );
        assert!(
            !entity.read_with(window, |setup, _| setup.gate().commit()),
            "a stopped setup does not swap"
        );
    }

    /// The bounds of the parts the mirroring test compares on the page `host` opens, in the language of `code`.
    fn parts(
        code: &str,
        host: &Arc<FakeHost>,
        inline: bool,
        ids: &[&'static str],
        cx: &mut TestAppContext,
    ) -> Vec<Bounds<Pixels>> {
        let (_entity, window, _calls) = drawn(code, host, false, inline, cx);
        ids.iter()
            .map(|id| {
                window
                    .debug_bounds(id)
                    .unwrap_or_else(|| panic!("{code}: the page has {id}"))
            })
            .collect()
    }

    #[gpui_kit::test]
    fn rtl_setup_pages_mirror(cx: &mut TestAppContext) {
        let middle = px(WINDOW_WIDTH / 2.);
        // Each window gets a host of its own: an install outcome is used up by the window that runs it.
        let host = |name: &str| -> Arc<FakeHost> {
            Arc::new(match name {
                "start" => {
                    let mut classic = FakeHost::ok(Installed::Classic);
                    classic.priority = true;
                    classic
                }
                "consent" => FakeHost::ok(Installed::None),
                "error" => {
                    let failing = answered(Installed::None);
                    *failing.outcome.lock().expect("outcome") = Some(Err(InstallError::AlreadyRunning));
                    failing
                }
                _ => answered(Installed::None),
            })
        };
        let pages: Vec<(&str, bool, Vec<&'static str>)> = vec![
            ("start", false, vec!["setup-logo", "setup-close", "setup-primary"]),
            ("consent", false, vec!["setup-logo", "setup-close", "setup-primary"]),
            ("progress", false, vec!["setup-logo", "setup-stop"]),
            ("done", true, vec!["setup-logo", "setup-close", "setup-primary"]),
            (
                "error",
                true,
                vec!["setup-logo", "setup-copy", "setup-close", "setup-primary"],
            ),
        ];
        for (name, inline, ids) in pages {
            let english = parts("EN", &host(name), inline, &ids, cx);
            assert!(english[0].left() < middle, "{name}, English: the logo is at the left");
            let last = english.len() - 1;
            assert!(
                english[last].right() > middle,
                "{name}, English: the last button is at the right"
            );
            for pair in english[1..].windows(2) {
                assert!(
                    pair[0].right() <= pair[1].left(),
                    "{name}, English: the primary button is last: {pair:?}"
                );
            }
            for code in ["AR", "HE"] {
                let mirrored = parts(code, &host(name), inline, &ids, cx);
                assert!(mirrored[0].right() > middle, "{name}, {code}: the logo is at the right");
                assert!(
                    mirrored[last].left() < middle,
                    "{name}, {code}: the last button is at the left"
                );
                for pair in mirrored[1..].windows(2) {
                    assert!(
                        pair[1].right() <= pair[0].left(),
                        "{name}, {code}: the primary button is first from the left: {pair:?}"
                    );
                }
            }
        }
    }

    /// Presses the left button at `at` and returns what GPUI's dispatch answered, the value gpui-pre-windows reads before it hands a
    /// non-client press to `DefWindowProc`; the release follows with `release_left`.
    pub(crate) fn press_left(window: &mut VisualTestContext, at: Point<Pixels>) -> (bool, bool) {
        let result = window.update(|window, cx| {
            window.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: at,
                    modifiers: Modifiers::none(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            )
        });
        (result.propagate, result.default_prevented)
    }

    /// Releases the left button at `at`.
    pub(crate) fn release_left(window: &mut VisualTestContext, at: Point<Pixels>) {
        window.update(|window, cx| {
            window.dispatch_event(
                PlatformInput::MouseUp(MouseUpEvent {
                    button: MouseButton::Left,
                    position: at,
                    modifiers: Modifiers::none(),
                    click_count: 1,
                }),
                cx,
            )
        });
        window.run_until_parked();
    }

    /// G-05-18: on Windows a press on a title-bar child arrives as a caption press, and gpui-pre-windows hands it to `DefWindowProc`,
    /// whose move loop swallows the release, unless a listener stopped it. The test platform has no move loop, so the test checks the
    /// dispatch result that gpui-pre-windows reads, then that the release closes the window.
    #[gpui_kit::test]
    fn setup_title_close_mark_closes_on_one_click(cx: &mut TestAppContext) {
        let host = Arc::new(answered(Installed::None));
        let (entity, window, _calls) = drawn("EN", &host, false, true, cx);
        assert!(
            entity.read_with(window, |setup, _| setup.may_close()),
            "the page lets the window close"
        );
        let windows = window.cx.windows().len();
        let at = window
            .debug_bounds("setup-title-close")
            .expect("the close mark")
            .center();
        let (propagate, prevented) = press_left(window, at);
        assert!(
            !propagate,
            "the press on the close mark is stopped (G-05-18): otherwise Windows starts a caption move that swallows the release"
        );
        assert!(prevented, "the press on the close mark prevents the default");
        release_left(window, at);
        assert_eq!(window.cx.windows().len(), windows - 1, "one click closes the window");
    }

    #[gpui_kit::test]
    fn the_title_bar_has_the_close_mark_at_the_end_edge(cx: &mut TestAppContext) {
        let middle = px(WINDOW_WIDTH / 2.);
        let english = parts(
            "EN",
            &Arc::new(answered(Installed::None)),
            true,
            &["window-title", "setup-title-close"],
            cx,
        );
        assert!(
            english[0].left() < middle && english[1].left() > middle,
            "English: title at the left, close at the right"
        );
        for code in ["AR", "HE"] {
            let mirrored = parts(
                code,
                &Arc::new(answered(Installed::None)),
                true,
                &["window-title", "setup-title-close"],
                cx,
            );
            assert!(
                mirrored[0].right() > middle && mirrored[1].right() < middle,
                "{code}: title at the right, close at the left"
            );
        }
    }
}
