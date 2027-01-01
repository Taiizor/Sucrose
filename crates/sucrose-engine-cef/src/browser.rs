//! Windowed CEF browser hosted as a child of a renderer's desktop surface (D-013, D-32, D-036), on Windows and macOS.
//! The host, its handlers, the pump, the settings, the close loop and the freeze are shared; only making, showing,
//! hiding, resizing and destroying the browser's window (Windows) or view (macOS) is per OS, in the module `window`.
//!
//! [Findings 1 of the Phase 4 research] CEF runs on the thread that created the surface, with the external message
//! pump: CEF asks to be pumped through `OnScheduleMessagePumpWork` (see [`CefStart::wake`]), the renderer's loop calls
//! [`CefHost::do_work`] on that wake and on its pump timer, and there is no second message loop and no
//! multi-threaded message loop. Every method of [`CefHost`] must be called on that one thread.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicU8},
    time::Duration,
};

#[cfg(any(test, has_cef))]
use std::sync::{Mutex, PoisonError};
pub use sucrose_engine_web::keys::{KeyAction, key_action};
use sucrose_engine_web::{
    args::{SucroseInputs, Switch},
    js::PageCall,
    pages,
    profile::ProfileLease,
};
use sucrose_platform::{Permission, PermissionState, input::InputEvent};

#[cfg(all(windows, has_cef))]
#[path = "browser/window_win.rs"]
mod window;

#[cfg(all(target_os = "macos", has_cef))]
#[path = "browser/window_mac.rs"]
mod window;

/// The longest the pump timer waits between two pump calls (about 30 Hz): CEF's own sample's safety net for work it
/// forgot to announce.
pub const MAX_PUMP_DELAY_MS: u32 = 33;

/// Why the CEF engine did not start. Every variant is a value for the renderer to report, never a panic (T-04-07).
#[derive(Debug, thiserror::Error)]
pub enum CefError {
    /// This build or this OS has no CEF host (a processor without a pinned dist, other systems than Windows and macOS).
    #[error("CEF is not available on this system")]
    Unsupported,
    /// `libcef.dll` or the macOS framework (or a file it needs) is missing or cannot be loaded.
    #[error("the CEF files are missing or cannot be loaded: {0}")]
    Load(String),
    /// CEF refused to initialise.
    #[error("CEF could not be initialised ({0})")]
    Initialize(String),
    /// CEF could not create the browser window.
    #[error("CEF could not create the browser window")]
    CreateBrowser,
    /// A call on the browser's window or view failed.
    #[error("the browser window could not be moved: {0}")]
    Window(String),
}

/// What a page-load report callback looks like: the address and the HTTP status of the main frame.
pub type LoadedCallback = Arc<dyn Fn(&str, i32) + Send + Sync>;

/// What the page-calls callback looks like: given the address and HTTP status of a main frame that finished loading, the
/// scripts to run in it, in order (WAPI-01, WAPI-02).
pub type PageCallsCallback = Arc<dyn Fn(&str, i32) -> Vec<PageCall> + Send + Sync>;

/// Whether the page of a CEF browser produces frames again after the latest Heavy resume (D-044). The Heavy step clears it
/// when it hides the page; after the resume it is set once Chromium has run two animation frames for the page
/// ([`TWO_FRAMES`]), which it does only for a visible page that paints, or at once when Chromium cannot be asked. The
/// renderer keeps the held frame above the browser window at least a second and until then (debug session
/// cef-heavy-resume-stays-black: the shown window was black until Chromium's first frame). Shared by the host on the
/// surface thread and the engine handle.
#[derive(Debug)]
pub struct Repainted {
    /// The DevTools message id of the evaluation that waits for the frames, 0 while none is pending.
    #[cfg(any(test, has_cef))]
    pending: std::sync::atomic::AtomicI32,
    shown: std::sync::atomic::AtomicBool,
}

impl Default for Repainted {
    /// A page that was never hidden shows its picture.
    fn default() -> Self {
        Self {
            #[cfg(any(test, has_cef))]
            pending: std::sync::atomic::AtomicI32::new(0),
            shown: std::sync::atomic::AtomicBool::new(true),
        }
    }
}

impl Repainted {
    /// Whether the page produces frames again (or was never hidden).
    #[must_use]
    pub fn shown(&self) -> bool {
        self.shown.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The page was hidden: it shows nothing of its own until it is shown and has painted again.
    #[cfg(any(test, has_cef))]
    fn clear(&self) {
        self.pending.store(0, std::sync::atomic::Ordering::SeqCst);
        self.shown.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    /// The page was shown again and its frames were asked for under the DevTools message `id`; an id of 0 means CEF
    /// refused the call, and without an answer to wait for the page counts as shown.
    #[cfg(any(test, has_cef))]
    fn wait_for(&self, id: i32) {
        if id == 0 {
            self.pending.store(0, std::sync::atomic::Ordering::SeqCst);
            self.shown.store(true, std::sync::atomic::Ordering::SeqCst);
        } else {
            self.pending.store(id, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// DevTools answered the message `id`, a success or not: when it is the pending evaluation, the page has had its
    /// frames (or cannot have them, which waits no longer either). `true` when it was.
    #[cfg(any(test, has_cef))]
    fn answered(&self, id: i32) -> bool {
        let ordering = std::sync::atomic::Ordering::SeqCst;
        let pending = id != 0 && self.pending.compare_exchange(id, 0, ordering, ordering).is_ok();
        if pending {
            self.shown.store(true, ordering);
        }
        pending
    }
}

/// What the renderer hands to [`CefHost::start`].
pub struct CefStart {
    /// The CEF log file of this renderer (`CefRenderer-<slot>.log`).
    pub log_file: PathBuf,
    /// The executable CEF starts for its subprocesses on Windows: this one (D-036). On macOS CEF starts the helper app
    /// instead, which the host finds itself.
    pub subprocess_path: PathBuf,
    /// Wakes the surface thread so it calls [`CefHost::do_work`]; called from any thread.
    pub wake: Arc<dyn Fn() + Send + Sync>,
    /// Called on the surface thread with the address and HTTP status each time the main frame finishes loading.
    pub on_loaded: LoadedCallback,
    /// Asked on the surface thread each time the main frame finishes loading, before [`CefStart::on_loaded`]: the
    /// scripts it returns run in that frame in order, each logged as a `page call` at debug. The page gets no host
    /// object and no message channel; a call is a one-way script string (legacy parity).
    pub page_calls: PageCallsCallback,
    /// The folders the virtual origin serves, in lookup order: the theme folder, then the generated-content folder.
    pub roots: Vec<PathBuf>,
    /// The browser profile this instance runs on (D-33, D-35); `None` runs on in-memory caches, which keep nothing.
    /// The host keeps the lease until CEF has shut down, so the folder stays this instance's all that time.
    pub profile: Option<Arc<ProfileLease>>,
    /// Whether the user allowed invalid TLS certificates (D-12, `Engine.AllowInvalidCertificates`); off by default.
    pub allow_invalid_certificates: bool,
    /// The user's Chromium switches (D-17); Sucrose's own are computed from [`CefStart::sucrose`] and merged in.
    pub arguments: Vec<Switch>,
    /// What Sucrose's own switches are computed from: hardware acceleration, the debugging port of this renderer, the
    /// Windows build and whether this is macOS.
    pub sucrose: SucroseInputs,
    /// Whether developer mode is on (D-13): the context menu has Inspect, and F12 and Ctrl+Shift+I open DevTools. Off,
    /// the menu is empty and the DevTools shortcuts are swallowed. DevTools never open by themselves.
    pub developer_mode: bool,
    /// `General.UserAgent` as the service decided it (legacy `CefSettings.UserAgent`); empty keeps CEF's own.
    pub user_agent: String,
    /// A script that runs in every new document before the page's own scripts: the time base shim of a Web or Url page
    /// that is part of a theme group (D-04). `None` for a single wallpaper and for a generated page.
    pub document_start_script: Option<String>,
    /// The level (0..=100) the page applies to its own sound, on a system that has no volume per process: the page volume
    /// script (D-045) then runs at the start of every document, again with the newest level when a page has loaded, and at
    /// each [`CefHost::set_page_volume`]. `None` leaves the sound to the audio sessions (Windows), and for a generated
    /// page, which applies the volume itself.
    pub page_volume: Option<u8>,
}

impl std::fmt::Debug for CefStart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CefStart")
            .field("log_file", &self.log_file)
            .field("subprocess_path", &self.subprocess_path)
            .finish_non_exhaustive()
    }
}

/// What the Heavy step of a CEF page got done (D-044): the page's lifecycle was frozen over the in-process DevTools protocol,
/// or, when that method was refused, the page's CPU was throttled, or only its window was hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freeze {
    /// `Page.setWebLifecycleState` frozen was accepted: timers, scripts and media of the page stop.
    Lifecycle,
    /// The lifecycle method was refused; `Emulation.setCPUThrottlingRate` was accepted.
    Throttled,
    /// Both methods were refused; the page is hidden and nothing more.
    HiddenOnly,
}

impl Freeze {
    /// Whether the page lifecycle is frozen.
    #[must_use]
    pub fn frozen(self) -> bool {
        self == Self::Lifecycle
    }
}

/// The CPU throttling rate a page gets when its lifecycle cannot be frozen: 20 times slower.
pub const THROTTLE_RATE: i32 = 20;

/// The expression a Heavy resume evaluates in the page: a promise that settles in the page's second animation frame.
/// Chromium runs animation frames only for a page that is visible and produces frames, so the answer says the page paints
/// again; it comes about 10 ms after the show, before those frames are surely on screen (black was seen up to 0.05 s
/// after the show), which the second the renderer keeps the held frame at least covers.
pub const TWO_FRAMES: &str =
    "new Promise(function(done){requestAnimationFrame(function(){requestAnimationFrame(function(){done(0);});});})";

/// The script every new document runs before the page's own scripts: the page volume script at `page_volume`, when the
/// page applies the volume itself, then the time base shim, when there is one. `None` when there is neither.
#[must_use]
pub fn document_script(page_volume: Option<u8>, time_base: Option<&str>) -> Option<String> {
    match (page_volume.map(pages::page_volume_shim), time_base) {
        (Some(volume), Some(time_base)) => Some(format!("{volume}\n;{time_base}")),
        (Some(volume), None) => Some(volume),
        (None, time_base) => time_base.map(str::to_owned),
    }
}

/// The size of the browser window for a surface rectangle (left, top, right, bottom): at least 1x1.
#[must_use]
pub fn browser_size(rect: [i32; 4]) -> (i32, i32) {
    let [left, top, right, bottom] = rect;
    (right.saturating_sub(left).max(1), bottom.saturating_sub(top).max(1))
}

/// The `root_cache_path` and `cache_path` CEF gets for a profile folder: both are that folder, made absolute (CEF
/// requires it), so the persistent profile (the primary monitor's renderer) is exactly `<data_dir>/Web/Cef` (D-35). No
/// profile gives two empty paths, which CEF reads as in-memory caches (nothing is kept).
///
/// # Errors
/// `CefError::Initialize` for a folder that cannot be made absolute or is not valid UTF-8.
pub fn profile_paths(profile: Option<&Path>) -> Result<(String, String), CefError> {
    let Some(folder) = profile else {
        return Ok((String::new(), String::new()));
    };
    let absolute = std::path::absolute(folder)
        .map_err(|error| CefError::Initialize(format!("the profile folder path cannot be made absolute: {error}")))?;
    let text = absolute
        .to_str()
        .ok_or_else(|| CefError::Initialize("the profile folder path is not valid UTF-8".to_owned()))?
        .to_owned();
    Ok((text.clone(), text))
}

/// The Chromium switch that makes the browser accept every invalid TLS certificate. CEF no longer has a settings field
/// for it, so the browser process appends this switch itself, and only when the user allowed invalid certificates.
pub const IGNORE_CERTIFICATE_ERRORS_SWITCH: &str = "ignore-certificate-errors";

/// The Chromium switch that names the user data folder. CEF keeps its profile in `root_cache_path` and hands that folder
/// to Chromium internally, never on the command line, but Chrome's early startup check only looks at the command line:
/// without this switch it removes `--disable-web-security` (a legacy default, D-17) and the page runs with CORS and
/// the same-origin rules on, unlike the legacy CefSharp app and WebView2.
pub const USER_DATA_DIR_SWITCH: &str = "user-data-dir";

/// The profile and certificate values of the CEF settings, decided before CEF is touched so they can be tested.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsValues {
    /// `root_cache_path`, see [`profile_paths`].
    pub root_cache_path: String,
    /// `cache_path`, see [`profile_paths`].
    pub cache_path: String,
    /// Whether invalid TLS certificates are accepted (D-12): only when the user allowed it, never by default.
    pub ignore_certificate_errors: bool,
    /// The value of [`USER_DATA_DIR_SWITCH`] for the browser process: the profile folder, which CEF uses as the user
    /// data folder anyway (`root_cache_path` wins over the switch), so the switch moves nothing. `None` for in-memory
    /// caches, which have no folder.
    pub user_data_dir: Option<String>,
    /// The user agent CEF reports for every page and frame; empty for CEF's own.
    pub user_agent: String,
}

/// The settings values for a profile folder, the user's Allow invalid certificates choice (D-12) and the user agent
/// the service decided on (empty keeps CEF's own).
///
/// # Errors
/// See [`profile_paths`].
pub fn settings_values(
    profile: Option<&Path>,
    allow_invalid_certificates: bool,
    user_agent: &str,
) -> Result<SettingsValues, CefError> {
    let (root_cache_path, cache_path) = profile_paths(profile)?;
    let user_data_dir = (!root_cache_path.is_empty()).then(|| root_cache_path.clone());
    Ok(SettingsValues {
        root_cache_path,
        cache_path,
        ignore_certificate_errors: allow_invalid_certificates,
        user_data_dir,
        user_agent: user_agent.to_owned(),
    })
}

/// The paths of CEF's settings that differ by OS, as the window module of this OS gives them; an empty one stays CEF's
/// own default.
#[cfg(has_cef)]
struct SettingsPaths {
    browser_subprocess_path: String,
    framework_dir_path: String,
    main_bundle_path: String,
}

/// `path` as the text CEF takes; `what` names it in the error.
#[cfg(has_cef)]
fn utf8(path: &Path, what: &str) -> Result<String, CefError> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| CefError::Initialize(format!("the {what} path is not valid UTF-8")))
}

/// How long [`CefHost::start`] waits on macOS for CEF's context to be ready, before which CEF makes no browser.
#[cfg(any(test, has_cef))]
const CONTEXT_TIMEOUT: Duration = Duration::from_secs(30);

/// How long [`CefHost::start`] waits for DevTools to take the script of the document start before it loads the page all
/// the same. The answer needs Chromium's first renderer process, without which no page loads either: a virus scanner that
/// had not seen the program yet kept it back for about 20 s.
#[cfg(has_cef)]
const SCRIPT_TIMEOUT: Duration = Duration::from_secs(30);

/// What came of the registration of the script every new document runs first.
#[cfg(has_cef)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DocumentStart {
    /// Every document that starts from now on runs the script before its own.
    InPlace,
    /// CEF or DevTools refused a call.
    Refused,
    /// DevTools did not answer within [`SCRIPT_TIMEOUT`].
    NoAnswer,
}

/// The answers DevTools gave, by the number of the call. An answer can come before the call has returned its number, so
/// all of them are kept.
#[cfg(any(test, has_cef))]
#[derive(Debug, Default)]
struct Answers(Mutex<Vec<(i32, bool)>>);

#[cfg(any(test, has_cef))]
impl Answers {
    /// DevTools answered the call `id`, with a success or not.
    fn note(&self, id: i32, success: bool) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((id, success));
    }

    /// Whether DevTools took every one of `calls`; `None` while an answer is missing that can still change it. The number
    /// 0 is a call CEF refused itself.
    fn taken(&self, calls: [i32; 2]) -> Option<bool> {
        let given = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let answers = calls.map(|call| match call {
            0 => Some(false),
            _ => given.iter().find_map(|(id, success)| (*id == call).then_some(*success)),
        });
        if answers.contains(&Some(false)) {
            Some(false)
        } else if answers.contains(&None) {
            None
        } else {
            Some(true)
        }
    }
}

/// Runs `step` until `ready` says yes or `limit` has passed. `true` when it is ready.
#[cfg(any(test, has_cef))]
fn wait_until(ready: impl Fn() -> bool, mut step: impl FnMut(), limit: Duration) -> bool {
    let started = std::time::Instant::now();
    while !ready() {
        if started.elapsed() >= limit {
            return false;
        }
        step();
    }
    true
}

/// How long the pump timer waits after a pump call, given the delay CEF last asked for: asap becomes 1 ms, nothing
/// asked becomes [`MAX_PUMP_DELAY_MS`], and no delay is longer than that.
#[must_use]
pub fn next_pump_delay_ms(requested: Option<i64>) -> u32 {
    match requested {
        Some(delay) if delay <= 0 => 1,
        Some(delay) => u32::try_from(delay).unwrap_or(MAX_PUMP_DELAY_MS).min(MAX_PUMP_DELAY_MS),
        None => MAX_PUMP_DELAY_MS,
    }
}

/// How long [`CefHost::close`] pumps for the browser and its DevTools window to go away before it gives up and shuts CEF
/// down anyway.
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

/// How long [`CefHost::close`] waits for an open DevTools window to go before it closes the browser all the same. Chromium
/// gives a page half a second to answer that it is left and as much again to unload, and the service gives a closing
/// renderer 2 s before it ends it, so the browser keeps the other second.
pub const DEVTOOLS_CLOSE_TIMEOUT: Duration = Duration::from_secs(1);

/// How long [`CefHost::close`] waits for CEF to be ready to close the browser (`DoClose`) before it destroys the
/// browser window anyway: a page whose unload handlers hang must not keep the window alive until CEF shuts down.
pub const FORCED_TEAR_DOWN_AFTER: Duration = Duration::from_secs(3);

/// What one turn of the close loop of [`CefHost::close`] does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseStep {
    /// Ask CEF to close the browser: no DevTools window is open any more, or it did not close in time.
    CloseBrowser,
    /// `OnBeforeClose` came for the browser and for every DevTools window: they are gone and CEF can shut down.
    Done,
    /// Destroy the browser window, which completes the close: CEF is ready (`DoClose` came) or never got ready in
    /// time.
    TearDown,
    /// Pump CEF and look again.
    Pump,
    /// The time is up: CEF shuts down with the browser or a DevTools window still open.
    GiveUp,
}

/// How far the close of a [`CefHost`] has come.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CloseProgress {
    /// How many DevTools windows of the page and of its popups are open ([`devtools_open`]).
    pub devtools: usize,
    /// CEF was asked to close the browser.
    pub asked: bool,
    /// CEF is ready to close it (`DoClose` came).
    pub ready: bool,
    /// Its window was destroyed.
    pub torn_down: bool,
    /// It is gone (`OnBeforeClose` came).
    pub closed: bool,
}

/// Whether a DevTools window still holds something of Chromium: its page, or the window after it. CEF says
/// `OnBeforeClose` once the page is gone. The window closes in a task of its own, before or after that, and only its end
/// takes Chrome's `Browser` apart (`BrowserWidget::OnNativeWidgetDestroyed`). `window_gone` is `None` for a window nobody
/// watches; its page alone counts.
#[must_use]
pub fn devtools_open(page: bool, window_gone: Option<bool>) -> bool {
    page || window_gone == Some(false)
}

/// The next step of the close loop, given how far the close has come and how long it has taken.
///
/// DevTools go first, and CEF does not shut down while a window of them may still go. A DevTools window is a browser window
/// of Chrome's own, and one that is left when CEF shuts down is taken apart after the services of Chromium it uses: the
/// renderer crashed in `CefShutdown`, below `Browser::~Browser`, on every macOS leg of run 51877372415, and once more in
/// run 53119116036, where only the page was waited for ([`devtools_open`]). Without DevTools the browser is closed at once,
/// with no pump call before.
#[must_use]
pub fn close_step(progress: CloseProgress, elapsed: Duration) -> CloseStep {
    let CloseProgress {
        devtools,
        asked,
        ready,
        torn_down,
        closed,
    } = progress;
    if !asked {
        return if devtools > 0 && elapsed < DEVTOOLS_CLOSE_TIMEOUT {
            CloseStep::Pump
        } else {
            CloseStep::CloseBrowser
        };
    }
    if closed && devtools == 0 {
        CloseStep::Done
    } else if elapsed >= CLOSE_TIMEOUT {
        CloseStep::GiveUp
    } else if !closed && !torn_down && (ready || elapsed >= FORCED_TEAR_DOWN_AFTER) {
        CloseStep::TearDown
    } else {
        CloseStep::Pump
    }
}

/// What the life span handler answers to CEF's `DoClose` for a browser. For a windowed browser CEF's default (0) posts
/// `WM_CLOSE` to the browser's top-level ancestor; the wallpaper browser is a child of the desktop surface, so that
/// ancestor is the shell's Progman (or its `WorkerW`), and `WM_CLOSE` to Progman opens the Shut Down Windows dialog.
/// So the wallpaper browser answers 1 and Sucrose completes the close itself by destroying the browser window. A popup
/// a page opened (`window.open`) is a top-level window of its own and keeps CEF's default, which closes that popup.
#[must_use]
pub fn do_close_answer(popup: bool) -> i32 {
    i32::from(!popup)
}

/// Where a focus request of the browser comes from, CEF's `cef_focus_source_t` without its types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusRequest {
    /// CEF focuses the browser because a page load started: the address the browser is made with (every wallpaper
    /// start) and every [`CefHost::navigate`].
    Navigation,
    /// Something gave the browser the focus: `CefBrowserHost::SetFocus` or a `WM_SETFOCUS` of the browser window.
    System,
}

/// What the focus handler answers to CEF's `OnSetFocus`; 1 cancels the focus. By default CEF focuses the widget
/// (`::SetFocus`) whenever the host loads an address, and in the input state the desktop surface shares with the shell
/// that takes the keyboard focus of the desktop and activates its top-level window (Progman), which can take the
/// foreground from the user's window (debug session cef-start-steals-focus). So the wallpaper browser cancels a navigation's focus, as the legacy
/// host did (CefSharp's default focus handler); the page gets the focus from a forwarded click instead, which Chromium
/// handles by focusing itself. A popup of the page is a window of its own and keeps CEF's default.
#[must_use]
pub fn set_focus_answer(popup: bool, request: FocusRequest) -> i32 {
    i32::from(!popup && request == FocusRequest::Navigation)
}

/// `CEF_MEDIA_PERMISSION_DEVICE_AUDIO_CAPTURE` of `cef_media_access_permission_types_t`: the microphone.
pub const DEVICE_AUDIO_CAPTURE: u32 = 1 << 0;
/// `CEF_MEDIA_PERMISSION_DEVICE_VIDEO_CAPTURE`: the camera.
pub const DEVICE_VIDEO_CAPTURE: u32 = 1 << 1;
/// `CEF_MEDIA_PERMISSION_DESKTOP_AUDIO_CAPTURE`: the sound of the screen.
pub const DESKTOP_AUDIO_CAPTURE: u32 = 1 << 2;
/// `CEF_MEDIA_PERMISSION_DESKTOP_VIDEO_CAPTURE`: the picture of the screen.
pub const DESKTOP_VIDEO_CAPTURE: u32 = 1 << 3;

/// What a page's request for a media device gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaAnswer {
    /// The devices of these bits, which are the requested ones: CEF grants no part of a request.
    Grant(u32),
    /// Nothing.
    Refuse,
    /// Nobody was asked about these devices yet.
    Ask(Vec<Permission>),
}

/// The answer to a request for `requested` with what [`sucrose_platform::Platform::permission_state`] says of the two
/// devices (06-CONTEXT D-61, D-65 (1)). A bit of the screen, an unknown one and no bit at all refuse, as does a refused
/// device or one the OS says nothing about.
#[must_use]
pub fn media_answer(
    requested: u32,
    microphone: Option<PermissionState>,
    camera: Option<PermissionState>,
) -> MediaAnswer {
    if requested == 0 || requested & !(DEVICE_AUDIO_CAPTURE | DEVICE_VIDEO_CAPTURE) != 0 {
        return MediaAnswer::Refuse;
    }
    let mut ask = Vec::new();
    for (bit, device, state) in [
        (DEVICE_AUDIO_CAPTURE, Permission::Microphone, microphone),
        (DEVICE_VIDEO_CAPTURE, Permission::Camera, camera),
    ] {
        if requested & bit == 0 {
            continue;
        }
        match state {
            Some(PermissionState::Granted) => {}
            Some(PermissionState::NotAsked) => ask.push(device),
            Some(PermissionState::Denied) | None => return MediaAnswer::Refuse,
        }
    }
    if ask.is_empty() {
        MediaAnswer::Grant(requested)
    } else {
        MediaAnswer::Ask(ask)
    }
}

/// What answers one waiting media request: CEF's callback, a fake in the tests.
pub trait MediaReply {
    /// The page gets the devices of `bits`.
    fn allow(&self, bits: u32);
    /// The page gets nothing.
    fn refuse(&self);
}

/// A request whose answer is there. [`Answered::send`] gives it, once the lock of the list is free: CEF runs code of its
/// own inside the call.
#[must_use]
#[derive(Debug)]
pub struct Answered<R> {
    reply: R,
    requested: u32,
    granted: bool,
}

impl<R: MediaReply> Answered<R> {
    /// Tells the page, and the log, without the page's address.
    pub fn send(self) {
        let requested = self.requested;
        if self.granted {
            tracing::info!(requested, "a page gets the microphone or the camera");
            self.reply.allow(requested);
        } else {
            tracing::info!(
                requested,
                "a page asked for the microphone, the camera or the screen, which is refused"
            );
            self.reply.refuse();
        }
    }
}

/// What [`CaptureRequests::add`] leaves to do.
#[derive(Debug)]
pub struct Taken<R> {
    /// The answer of a request that needs nobody's word.
    pub answered: Option<Answered<R>>,
    /// The devices to ask macOS about, each named once in the life of the list.
    pub ask: Vec<Permission>,
}

/// macOS has not answered about a device.
const NO_WORD: u8 = 0;
/// macOS answered yes.
const SAID_YES: u8 = 1;
/// macOS answered no.
const SAID_NO: u8 = 2;

/// What macOS answered in this process about each device, written on the thread of the answer. It is kept because the
/// "no" for a program without a usage text leaves the state of the device at "not asked".
#[derive(Debug)]
struct Words {
    microphone: AtomicU8,
    camera: AtomicU8,
}

impl Default for Words {
    fn default() -> Self {
        Self {
            microphone: AtomicU8::new(NO_WORD),
            camera: AtomicU8::new(NO_WORD),
        }
    }
}

/// `state` with macOS's word in place of "not asked"; every other state counts more than an earlier word.
fn with_word(word: &AtomicU8, state: Option<PermissionState>) -> Option<PermissionState> {
    match (state, word.load(std::sync::atomic::Ordering::SeqCst)) {
        (Some(PermissionState::NotAsked), SAID_YES) => Some(PermissionState::Granted),
        (Some(PermissionState::NotAsked), SAID_NO) => Some(PermissionState::Denied),
        _ => state,
    }
}

/// The media requests that wait for the person's answer to macOS's question, and what macOS answered in this process.
pub struct CaptureRequests<R> {
    /// The waiting requests: the bits and what answers them.
    waiting: Vec<(u32, R)>,
    /// The devices macOS was asked about.
    asked: Vec<Permission>,
    words: Arc<Words>,
    /// The page is gone.
    closed: bool,
}

impl<R> Default for CaptureRequests<R> {
    fn default() -> Self {
        Self {
            waiting: Vec::new(),
            asked: Vec::new(),
            words: Arc::default(),
            closed: false,
        }
    }
}

impl<R: MediaReply> CaptureRequests<R> {
    /// Takes a new request with the two states as they are now: answered at once where they say enough, else kept.
    pub fn add(
        &mut self,
        requested: u32,
        reply: R,
        microphone: Option<PermissionState>,
        camera: Option<PermissionState>,
    ) -> Taken<R> {
        let answer = if self.closed {
            MediaAnswer::Refuse
        } else {
            self.answer_of(requested, microphone, camera)
        };
        if let MediaAnswer::Ask(devices) = answer {
            self.waiting.push((requested, reply));
            let ask: Vec<Permission> = devices
                .into_iter()
                .filter(|device| !self.asked.contains(device))
                .collect();
            self.asked.extend_from_slice(&ask);
            return Taken { answered: None, ask };
        }
        Taken {
            answered: Some(Answered {
                reply,
                requested,
                granted: answer != MediaAnswer::Refuse,
            }),
            ask: Vec::new(),
        }
    }

    /// Whether a request waits.
    #[must_use]
    pub fn waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// What takes macOS's answer about `device`, on any thread.
    pub fn hearer(&self, device: Permission) -> Box<dyn FnOnce(bool) + Send> {
        let words = Arc::clone(&self.words);
        Box::new(move |yes| {
            let word = match device {
                Permission::Microphone => &words.microphone,
                Permission::Camera => &words.camera,
                // No page asks for anything else.
                _ => return,
            };
            word.store(
                if yes { SAID_YES } else { SAID_NO },
                std::sync::atomic::Ordering::SeqCst,
            );
        })
    }

    /// The requests that wait no longer, with the two states as they are now.
    pub fn answer(&mut self, microphone: Option<PermissionState>, camera: Option<PermissionState>) -> Vec<Answered<R>> {
        let mut answered = Vec::new();
        for (requested, reply) in std::mem::take(&mut self.waiting) {
            match self.answer_of(requested, microphone, camera) {
                MediaAnswer::Ask(_) => self.waiting.push((requested, reply)),
                answer => answered.push(Answered {
                    reply,
                    requested,
                    granted: answer != MediaAnswer::Refuse,
                }),
            }
        }
        answered
    }

    /// The page is gone: every waiting request is refused, and so is every one that comes after this.
    pub fn close(&mut self) -> Vec<Answered<R>> {
        self.closed = true;
        std::mem::take(&mut self.waiting)
            .into_iter()
            .map(|(requested, reply)| Answered {
                reply,
                requested,
                granted: false,
            })
            .collect()
    }

    /// [`media_answer`] with the words macOS has given meanwhile.
    fn answer_of(
        &self,
        requested: u32,
        microphone: Option<PermissionState>,
        camera: Option<PermissionState>,
    ) -> MediaAnswer {
        media_answer(
            requested,
            with_word(&self.words.microphone, microphone),
            with_word(&self.words.camera, camera),
        )
    }
}

/// The command id of the context menu's Inspect item: the first id CEF leaves to applications (`MENU_ID_USER_FIRST`).
pub const INSPECT_COMMAND_ID: i32 = 26500;

/// The pump requests CEF made, kept until the surface thread serves them.
#[cfg(any(test, has_cef))]
struct Pump {
    requested: Mutex<Option<i64>>,
    wake: Arc<dyn Fn() + Send + Sync>,
    /// Whether a request wakes the surface thread already.
    waking: std::sync::atomic::AtomicBool,
}

#[cfg(any(test, has_cef))]
impl Pump {
    /// The requests of a host whose surface thread `wake` wakes. With `waking` false a request is only remembered until
    /// [`Pump::start_waking`]: a loop that does not run yet, as on macOS while CEF starts, keeps every wake and would
    /// begin with all of them.
    fn new(wake: Arc<dyn Fn() + Send + Sync>, waking: bool) -> Self {
        Self {
            requested: Mutex::new(None),
            wake,
            waking: std::sync::atomic::AtomicBool::new(waking),
        }
    }

    /// From now on a request wakes the surface thread. What was asked for before is served by the next pump call.
    fn start_waking(&self) {
        self.waking.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// CEF wants a pump call in `delay_ms` (any thread): remember the soonest and wake the surface thread.
    fn schedule(&self, delay_ms: i64) {
        {
            let mut requested = self.requested.lock().unwrap_or_else(PoisonError::into_inner);
            *requested = Some(requested.map_or(delay_ms, |old| old.min(delay_ms)));
        }
        if self.waking.load(std::sync::atomic::Ordering::SeqCst) {
            (self.wake)();
        }
    }

    fn take(&self) -> Option<i64> {
        self.requested.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    fn peek(&self) -> Option<i64> {
        *self.requested.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Keeps the external message pump from being entered again while it runs: a run loop nested inside CEF's work may ask
/// for another call, which then runs nothing and is made up for as soon as the running one is over, as CEF's own sample
/// does it.
#[cfg(any(test, has_cef))]
#[derive(Default)]
struct PumpGuard {
    /// A pump call runs now.
    working: std::sync::atomic::AtomicBool,
    /// Another pump call was asked for while one ran, and was left out.
    reentered: std::sync::atomic::AtomicBool,
}

#[cfg(any(test, has_cef))]
impl PumpGuard {
    /// Runs one pump call, `work`, and returns how many milliseconds the pump timer should wait before the next one.
    fn run(&self, pump: &Pump, work: impl FnOnce()) -> u32 {
        use std::sync::atomic::Ordering::SeqCst;
        if self.working.swap(true, SeqCst) {
            self.reentered.store(true, SeqCst);
            return 1;
        }
        let taken = pump.take();
        work();
        self.working.store(false, SeqCst);
        if self.reentered.swap(false, SeqCst) {
            pump.schedule(0);
        }
        // Work CEF asked for while it ran counts; a request that was due now was just served.
        next_pump_delay_ms(pump.peek().or(taken.filter(|delay| *delay > 0)))
    }
}

#[cfg(has_cef)]
mod imp {
    use std::{
        cell::{Cell, RefCell},
        sync::{
            Arc, Mutex, MutexGuard, PoisonError,
            atomic::{AtomicBool, Ordering},
        },
        thread::{self, ThreadId},
        time::Instant,
    };

    use cef::{args::Args, *};
    use sucrose_engine_web::{
        args::{Switch, is_feature_list, join_feature_lists, plan_cef_command_line},
        pages,
        youtube::{https_host, referer_for},
    };

    use super::{
        Answered, Answers, CONTEXT_TIMEOUT, CaptureRequests, CefError, CefStart, CloseProgress, CloseStep,
        DocumentStart, FocusRequest, Freeze, IGNORE_CERTIFICATE_ERRORS_SWITCH, INSPECT_COMMAND_ID, InputEvent,
        KeyAction, LoadedCallback, MediaReply, PageCallsCallback, Permission, ProfileLease, Pump, PumpGuard, Repainted,
        SCRIPT_TIMEOUT, THROTTLE_RATE, TWO_FRAMES, USER_DATA_DIR_SWITCH, close_step, devtools_open, do_close_answer,
        document_script, key_action, set_focus_answer, settings_values, utf8, wait_until, window,
    };

    /// `EVENTFLAG_SHIFT_DOWN` and `EVENTFLAG_CONTROL_DOWN` of a CEF key event's modifiers.
    const SHIFT_DOWN: u32 = 1 << 1;
    const CONTROL_DOWN: u32 = 1 << 2;

    /// What the handlers share with the host.
    struct Shared {
        /// `OnBeforeClose` came for the wallpaper browser.
        closed: AtomicBool,
        /// `close` has started: a `DoClose` now answers Sucrose's own `CloseBrowser`.
        closing: AtomicBool,
        /// `DoClose` came while closing: CEF waits for Sucrose to destroy the browser window.
        ready_to_close: AtomicBool,
        /// The DevTools windows of the page and of its popups.
        devtools: Arc<DevToolsWindows>,
        on_loaded: LoadedCallback,
        page_calls: PageCallsCallback,
        /// The browser was made on about:blank so that the document-start script could be registered before the page
        /// loads: the load end of that blank page is not the wallpaper's first frame.
        skip_blank: AtomicBool,
        /// The script to run in every page that has loaded, set only when DevTools did not take it at document start.
        late_script: Mutex<Option<String>>,
        /// The newest level of a page that applies the volume itself ([`CefStart::page_volume`]).
        page_volume: Mutex<Option<u8>>,
        /// A page has loaded that applies the volume itself: its script is there, from the document start or late.
        volume_in_page: AtomicBool,
        /// The media requests that wait for macOS's question (D-61). The lock is never held while macOS or CEF is
        /// called.
        captures: Mutex<CaptureRequests<MediaAccessCallback>>,
        /// Wakes the surface thread, so that the pump answers what waits.
        wake: Arc<dyn Fn() + Send + Sync>,
    }

    impl MediaReply for MediaAccessCallback {
        fn allow(&self, bits: u32) {
            self.cont(bits);
        }

        fn refuse(&self) {
            self.cancel();
        }
    }

    impl Shared {
        fn captures(&self) -> MutexGuard<'_, CaptureRequests<MediaAccessCallback>> {
            self.captures.lock().unwrap_or_else(PoisonError::into_inner)
        }

        /// A page asks for the devices of `requested` (D-61, D-65 (1)): answered at once where macOS has said enough,
        /// else kept while macOS asks the person.
        fn media_request(&self, requested: u32, callback: MediaAccessCallback) {
            let platform = sucrose_platform::current();
            let (microphone, camera) = (
                platform.permission_state(Permission::Microphone),
                platform.permission_state(Permission::Camera),
            );
            let taken = self.captures().add(requested, callback, microphone, camera);
            if let Some(answered) = taken.answered {
                answered.send();
            }
            for device in taken.ask {
                let heard = self.captures().hearer(device);
                let wake = Arc::clone(&self.wake);
                platform.request_permission(
                    device,
                    Box::new(move |yes| {
                        heard(yes);
                        wake();
                    }),
                );
            }
        }

        /// Answers the requests that wait no longer. macOS's answer comes on another thread, which only keeps it and
        /// wakes this one.
        fn answer_captures(&self) {
            if !self.captures().waiting() {
                return;
            }
            let platform = sucrose_platform::current();
            let (microphone, camera) = (
                platform.permission_state(Permission::Microphone),
                platform.permission_state(Permission::Camera),
            );
            let answered = self.captures().answer(microphone, camera);
            answered.into_iter().for_each(Answered::send);
        }
    }

    wrap_browser_process_handler! {
        struct PumpHandler {
            pump: Arc<Pump>,
            context_ready: Arc<AtomicBool>,
        }

        impl BrowserProcessHandler {
            fn on_context_initialized(&self) {
                self.context_ready.store(true, Ordering::SeqCst);
            }

            fn on_schedule_message_pump_work(&self, delay_ms: i64) {
                self.pump.schedule(delay_ms);
            }
        }
    }

    wrap_app! {
        struct HostApp {
            handler: BrowserProcessHandler,
            ignore_certificate_errors: bool,
            switches: Vec<Switch>,
            user_data_dir: Option<String>,
        }

        impl App {
            fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
                Some(self.handler.clone())
            }

            // The browser process gets the user's switches merged with Sucrose's own (D-17); the subprocesses inherit the
            // browser's command line. CEF's settings have no field for accepting invalid certificates, so the browser
            // process also adds Chromium's switch itself, and only when the user allowed it (D-12): there is no
            // OnCertificateError override, so everything else is rejected. Switches go in one by one through the
            // command line API, never through a shell (T-04-20). The profile folder also goes on as `--user-data-dir`,
            // unless the user's switches name one: Chrome's startup check drops `--disable-web-security` without it.
            fn on_before_command_line_processing(
                &self,
                process_type: Option<&CefString>,
                command_line: Option<&mut CommandLine>,
            ) {
                let browser_process = process_type.is_none_or(|kind| kind.to_string().is_empty());
                let Some(command_line) = command_line else { return };
                if !browser_process {
                    return;
                }
                for switch in &self.switches {
                    let name = CefString::from(switch.name.as_str());
                    match &switch.value {
                        Some(value) => {
                            // A feature list replaces the one already on the line. On macOS Sucrose's own holds what
                            // keeps CEF off the local network, so what is there already stays in it.
                            let value = if cfg!(target_os = "macos")
                                && is_feature_list(&switch.name)
                                && command_line.has_switch(Some(&name)) == 1
                            {
                                let have = CefString::from(&command_line.switch_value(Some(&name))).to_string();
                                join_feature_lists(&have, value)
                            } else {
                                value.clone()
                            };
                            command_line.append_switch_with_value(Some(&name), Some(&CefString::from(value.as_str())));
                        }
                        None => command_line.append_switch(Some(&name)),
                    }
                }
                if self.ignore_certificate_errors {
                    command_line.append_switch(Some(&CefString::from(IGNORE_CERTIFICATE_ERRORS_SWITCH)));
                }
                let user_data_dir_switch = CefString::from(USER_DATA_DIR_SWITCH);
                if let Some(folder) = &self.user_data_dir
                    && command_line.has_switch(Some(&user_data_dir_switch)) == 0
                {
                    command_line
                        .append_switch_with_value(Some(&user_data_dir_switch), Some(&CefString::from(folder.as_str())));
                }
            }
        }
    }

    wrap_life_span_handler! {
        struct SpanHandler {
            shared: Arc<Shared>,
        }

        impl LifeSpanHandler {
            // CEF's default answer would post WM_CLOSE to the browser's top-level ancestor, which for the wallpaper
            // browser is the shell's Progman: the Shut Down Windows dialog (see `do_close_answer`). The wallpaper
            // browser answers 1, so nothing reaches the shell; `CefHost::close` then destroys the browser window, and
            // a window.close() from the page is ignored: a wallpaper is not a browser tab, it stays open.
            fn do_close(&self, browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
                let popup = browser.is_some_and(|browser| browser.is_popup() == 1);
                if !popup {
                    if self.shared.closing.load(Ordering::SeqCst) {
                        self.shared.ready_to_close.store(true, Ordering::SeqCst);
                    } else {
                        tracing::warn!("the page asked to close its window, the wallpaper stays open");
                    }
                }
                do_close_answer(popup)
            }

            // A popup the page opened ends on its own; only the end of the wallpaper browser counts.
            fn on_before_close(&self, browser: Option<&mut Browser>) {
                if browser.is_some_and(|browser| browser.is_popup() == 1) {
                    return;
                }
                self.shared.closed.store(true, Ordering::SeqCst);
            }
        }
    }

    /// One DevTools window.
    struct DevToolsWindow {
        id: i32,
        /// The browser, until its page is gone.
        page: Option<Browser>,
        /// What tells that the window is gone too, once it has been looked up.
        window: Option<window::WindowEnd>,
    }

    /// The DevTools windows that are open: those of the page, of the popups it opened and of DevTools themselves.
    ///
    /// CEF's own calls do not reach them all. `CloseDevTools` closes the one window that inspects the browser it is called
    /// for, and `HasDevTools` cannot tell whether that window is gone: CEF forgets it in `CloseDevTools`, which only asks
    /// it to close (`CefDevToolsWindowRunner::CloseDevTools`).
    #[derive(Default)]
    struct DevToolsWindows(Mutex<Vec<DevToolsWindow>>);

    impl DevToolsWindows {
        fn list(&self) -> MutexGuard<'_, Vec<DevToolsWindow>> {
            self.0.lock().unwrap_or_else(PoisonError::into_inner)
        }

        /// How many are open; those that are gone leave the list.
        fn open(&self) -> usize {
            let mut open = self.list();
            open.retain(|one| devtools_open(one.page.is_some(), one.window.as_ref().map(window::WindowEnd::gone)));
            open.len()
        }

        /// Whether every page is gone and a window of one is still there.
        fn only_windows(&self) -> bool {
            self.open() > 0 && self.list().iter().all(|one| one.page.is_none())
        }

        fn add(&self, browser: &Browser) {
            self.list().push(DevToolsWindow {
                id: browser.identifier(),
                page: Some(browser.clone()),
                window: None,
            });
        }

        /// Looks up the windows that are not watched yet. CEF makes a DevTools window only after `OnAfterCreated`, so this
        /// comes once the call that shows it has returned.
        fn watch(&self) {
            // Not under the lock, as in `close`.
            let unwatched: Vec<Browser> = self
                .list()
                .iter()
                .filter(|one| one.window.is_none())
                .filter_map(|one| one.page.clone())
                .collect();
            for browser in unwatched {
                let Some(end) = window::WindowEnd::of(&browser) else {
                    tracing::debug!("a DevTools browser has no window yet, its end cannot be watched");
                    continue;
                };
                let id = browser.identifier();
                if let Some(one) = self.list().iter_mut().find(|one| one.id == id) {
                    one.window = Some(end);
                }
            }
        }

        /// Asks every window to close, the way `CloseDevTools` asks the one it knows.
        fn close(&self) {
            self.watch();
            // Not under the lock: CEF may call the handler from inside the call.
            let open: Vec<Browser> = self.list().iter().filter_map(|one| one.page.clone()).collect();
            for host in open.iter().filter_map(ImplBrowser::host) {
                host.close_browser(0);
            }
        }

        /// The page of the window with the browser `id` is gone; the window stays on the list until it is gone too.
        fn page_gone(&self, id: i32) {
            let page = self
                .list()
                .iter_mut()
                .find(|one| one.id == id)
                .and_then(|one| one.page.take());
            // The reference goes after the lock: it may be the last one, which ends the handler that holds this list.
            drop(page);
        }

        /// Lets go of the windows that are still open.
        fn forget(&self) {
            let left = std::mem::take(&mut *self.list());
            drop(left);
        }
    }

    wrap_life_span_handler! {
        struct DevToolsSpan {
            windows: Arc<DevToolsWindows>,
        }

        impl LifeSpanHandler {
            fn on_after_created(&self, browser: Option<&mut Browser>) {
                let Some(browser) = browser else { return };
                self.windows.add(browser);
                tracing::info!(windows = self.windows.open(), "DevTools window opened");
            }

            // The page of the window is gone; its window may still be there ([`devtools_open`]).
            fn on_before_close(&self, browser: Option<&mut Browser>) {
                let Some(browser) = browser else { return };
                self.windows.page_gone(browser.identifier());
            }
        }
    }

    wrap_client! {
        struct DevToolsClient {
            life_span: LifeSpanHandler,
        }

        impl Client {
            fn life_span_handler(&self) -> Option<LifeSpanHandler> {
                Some(self.life_span.clone())
            }
        }
    }

    wrap_load_handler! {
        struct PageLoadHandler {
            shared: Arc<Shared>,
        }

        impl LoadHandler {
            fn on_load_end(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, http_status_code: ::std::os::raw::c_int) {
                let Some(frame) = frame else { return };
                if frame.is_main() != 1 {
                    return;
                }
                let url = CefString::from(&frame.url()).to_string();
                if url == BLANK_PAGE && self.shared.skip_blank.load(Ordering::SeqCst) {
                    tracing::debug!("the blank page the document-start script was registered on finished loading");
                    return;
                }
                tracing::info!(url = ?url, status = http_status_code, "page loaded");
                // The fallback of a script DevTools did not take at document start: it runs now, late, in every page.
                let late = self.shared.late_script.lock().unwrap_or_else(PoisonError::into_inner).clone();
                if let Some(script) = late {
                    frame.execute_java_script(
                        Some(&CefString::from(script.as_str())),
                        Some(&CefString::from("sucrose://page-call")),
                        0,
                    );
                }
                // A page that applies the volume itself started at the level of the registration: it gets the newest one.
                let level = *self.shared.page_volume.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(level) = level {
                    frame.execute_java_script(
                        Some(&CefString::from(pages::page_volume_script(level).as_str())),
                        Some(&CefString::from("sucrose://page-call")),
                        0,
                    );
                    self.shared.volume_in_page.store(true, Ordering::SeqCst);
                    tracing::info!(level, "page volume applied");
                }
                // The page's own scripts have run by now: the calls go in before the first frame is reported.
                for call in (self.shared.page_calls)(&url, http_status_code) {
                    tracing::debug!(kind = call.kind, key = ?call.key, "page call");
                    frame.execute_java_script(
                        Some(&CefString::from(call.script.as_str())),
                        Some(&CefString::from(url.as_str())),
                        0,
                    );
                }
                (self.shared.on_loaded)(&url, http_status_code);
            }

            fn on_load_error(
                &self,
                _browser: Option<&mut Browser>,
                frame: Option<&mut Frame>,
                error_code: Errorcode,
                error_text: Option<&CefString>,
                failed_url: Option<&CefString>,
            ) {
                if frame.is_some_and(|frame| frame.is_main() != 1) {
                    return;
                }
                tracing::warn!(
                    code = ?error_code,
                    text = %error_text.map(ToString::to_string).unwrap_or_default(),
                    url = ?failed_url.map(ToString::to_string).unwrap_or_default(),
                    "the page failed to load"
                );
            }
        }
    }

    wrap_resource_request_handler! {
        struct RefererFill;

        impl ResourceRequestHandler {
            // The safety net of the YouTube page (D-14): a request to a YouTube host that carries no Referer gets the
            // virtual origin; a Referer that is there is never replaced.
            fn on_before_resource_load(
                &self,
                _browser: Option<&mut Browser>,
                _frame: Option<&mut Frame>,
                request: Option<&mut Request>,
                _callback: Option<&mut Callback>,
            ) -> ReturnValue {
                if let Some(request) = request {
                    let url = CefString::from(&request.url()).to_string();
                    let existing = CefString::from(&request.referrer_url()).to_string();
                    let existing = (!existing.is_empty()).then_some(existing.as_str());
                    if let Some(referer) = referer_for(&url, existing) {
                        request.set_referrer(Some(&CefString::from(referer.as_str())), ReferrerPolicy::ORIGIN);
                        tracing::debug!(host = ?https_host(&url).unwrap_or_default(), "referer filled");
                    }
                }
                ReturnValue::CONTINUE
            }
        }
    }

    wrap_request_handler! {
        struct PageRequests {
            fill: ResourceRequestHandler,
        }

        impl RequestHandler {
            // Only a request to a YouTube host gets a handler at all; every other request stays as CEF makes it.
            fn resource_request_handler(
                &self,
                _browser: Option<&mut Browser>,
                _frame: Option<&mut Frame>,
                request: Option<&mut Request>,
                _is_navigation: ::std::os::raw::c_int,
                _is_download: ::std::os::raw::c_int,
                _request_initiator: Option<&CefString>,
                _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
            ) -> Option<ResourceRequestHandler> {
                let url = CefString::from(&request?.url()).to_string();
                referer_for(&url, None).map(|_| self.fill.clone())
            }
        }
    }

    wrap_download_handler! {
        struct NoDownloads;

        impl DownloadHandler {
            // The legacy host cancels downloads: a wallpaper is not a download manager.
            fn can_download(
                &self,
                _browser: Option<&mut Browser>,
                _url: Option<&CefString>,
                _request_method: Option<&CefString>,
            ) -> ::std::os::raw::c_int {
                0
            }
        }
    }

    /// The address a browser is made on while a document-start script is registered before the wallpaper page loads.
    const BLANK_PAGE: &str = "about:blank";

    // Keeps what DevTools answered to the calls of `register_document_script`: whether each succeeded, and nothing else.
    wrap_dev_tools_message_observer! {
        struct AnswersObserver {
            answers: Arc<Answers>,
        }

        impl DevToolsMessageObserver {
            fn on_dev_tools_method_result(
                &self,
                _browser: Option<&mut Browser>,
                message_id: ::std::os::raw::c_int,
                success: ::std::os::raw::c_int,
                _result: Option<&[u8]>,
            ) {
                self.answers.note(message_id, success == 1);
            }
        }
    }

    /// Registers `script` with the DevTools protocol (`Page.addScriptToEvaluateOnNewDocument`) through the browser host
    /// in this process: it runs in every new document of the browser before the page's own scripts. Nothing opens a
    /// port or a channel; the page gets no way back.
    ///
    /// Chromium runs such a script only for a session with the `Page` domain enabled: without `Page.enable` it takes the
    /// script and never runs it (`InspectorPageAgent::DidCreateMainWorldContext` is a probe that `enable` turns on). And
    /// the next page can live in another process, whose session starts from what the answers of this one said. So both
    /// answers are awaited before the page may load, for at most [`SCRIPT_TIMEOUT`]; `step` runs CEF meanwhile.
    fn register_document_script(browser: &Browser, script: &str, step: impl FnMut()) -> DocumentStart {
        let Some(host) = browser.host() else {
            return DocumentStart::Refused;
        };
        let Some(mut params) = dictionary_value_create() else {
            return DocumentStart::Refused;
        };
        if params.set_string(Some(&CefString::from("source")), Some(&CefString::from(script))) != 1 {
            return DocumentStart::Refused;
        }
        let answers = Arc::new(Answers::default());
        // CEF asks the observer for as long as this is held.
        let Some(_observer) =
            host.add_dev_tools_message_observer(Some(&mut AnswersObserver::new(Arc::clone(&answers))))
        else {
            return DocumentStart::Refused;
        };
        let calls = [
            host.execute_dev_tools_method(0, Some(&CefString::from("Page.enable")), None),
            host.execute_dev_tools_method(
                0,
                Some(&CefString::from("Page.addScriptToEvaluateOnNewDocument")),
                Some(&mut params),
            ),
        ];
        if !wait_until(|| answers.taken(calls).is_some(), step, SCRIPT_TIMEOUT) {
            return DocumentStart::NoAnswer;
        }
        if answers.taken(calls) == Some(true) {
            DocumentStart::InPlace
        } else {
            DocumentStart::Refused
        }
    }

    /// What a DevTools method parameter holds: the Heavy step needs a word or a number, nothing else.
    enum Param<'a> {
        Text(&'a str),
        Number(i32),
    }

    /// Calls the DevTools protocol method `method` with the one parameter `key` through the browser host in this process
    /// (no port, no channel, no page text: fixed names and fixed values only, T-04-144). `true` when CEF took the call;
    /// the answer itself is not read.
    fn call_dev_tools(browser: &Browser, method: &str, key: &str, value: &Param<'_>) -> bool {
        let Some(host) = browser.host() else { return false };
        let Some(mut params) = dictionary_value_create() else {
            return false;
        };
        let key = CefString::from(key);
        let set = match value {
            Param::Text(text) => params.set_string(Some(&key), Some(&CefString::from(*text))),
            Param::Number(number) => params.set_int(Some(&key), *number),
        };
        set == 1 && host.execute_dev_tools_method(0, Some(&CefString::from(method)), Some(&mut params)) != 0
    }

    /// Asks the page of `browser`, over the in-process DevTools protocol, for the fixed promise [`TWO_FRAMES`]
    /// (`Runtime.evaluate` with `awaitPromise`): the answer comes to [`FramesObserver`] under the returned message id
    /// once the page has run two animation frames. 0 when CEF refused the call. Nothing of the answer is read but its
    /// arrival (T-04-144: fixed names and values, no page text).
    fn ask_for_frames(browser: &Browser) -> i32 {
        let Some(host) = browser.host() else { return 0 };
        let Some(mut params) = dictionary_value_create() else {
            return 0;
        };
        let set = params.set_string(Some(&CefString::from("expression")), Some(&CefString::from(TWO_FRAMES))) == 1
            && params.set_bool(Some(&CefString::from("awaitPromise")), 1) == 1;
        if !set {
            return 0;
        }
        host.execute_dev_tools_method(0, Some(&CefString::from("Runtime.evaluate")), Some(&mut params))
    }

    // Marks the page repainted when DevTools answers the evaluation `ask_for_frames` sent; every other answer and every
    // event is left alone.
    wrap_dev_tools_message_observer! {
        struct FramesObserver {
            repainted: Arc<Repainted>,
        }

        impl DevToolsMessageObserver {
            fn on_dev_tools_method_result(
                &self,
                _browser: Option<&mut Browser>,
                message_id: ::std::os::raw::c_int,
                _success: ::std::os::raw::c_int,
                _result: Option<&[u8]>,
            ) {
                if self.repainted.answered(message_id) {
                    tracing::info!(engine = "Cef", "the page produces frames again after the resume");
                }
            }
        }
    }

    /// Shows DevTools for `browser` in a window of its own, on top of nothing (never as a child of the wallpaper), at
    /// the page point `inspect_at` when given. Only ever called for a user action (D-13). The window counts in `windows`
    /// for as long as it is open.
    fn show_devtools(browser: &Browser, windows: &Arc<DevToolsWindows>, inspect_at: Option<&Point>) {
        let Some(host) = browser.host() else { return };
        let mut client = DevToolsClient::new(DevToolsSpan::new(Arc::clone(windows)));
        host.show_dev_tools(
            Some(&window::devtools_window_info()),
            Some(&mut client),
            None,
            inspect_at,
        );
        windows.watch();
    }

    wrap_context_menu_handler! {
        struct PageMenu {
            developer_mode: bool,
            devtools: Arc<DevToolsWindows>,
        }

        impl ContextMenuHandler {
            // The legacy host has no context menu, so it is cleared; in developer mode it keeps one item, Inspect
            // (D-13), which is the user's own action.
            fn on_before_context_menu(
                &self,
                _browser: Option<&mut Browser>,
                _frame: Option<&mut Frame>,
                _params: Option<&mut ContextMenuParams>,
                model: Option<&mut MenuModel>,
            ) {
                if let Some(model) = model {
                    model.clear();
                    if self.developer_mode {
                        model.add_item(INSPECT_COMMAND_ID, Some(&CefString::from("Inspect")));
                    }
                }
            }

            fn on_context_menu_command(
                &self,
                browser: Option<&mut Browser>,
                _frame: Option<&mut Frame>,
                params: Option<&mut ContextMenuParams>,
                command_id: ::std::os::raw::c_int,
                _event_flags: EventFlags,
            ) -> ::std::os::raw::c_int {
                if command_id != INSPECT_COMMAND_ID || !self.developer_mode {
                    return 0;
                }
                if let Some(browser) = browser {
                    let at = params.map(|params| Point {
                        x: params.xcoord(),
                        y: params.ycoord(),
                    });
                    show_devtools(browser, &self.devtools, at.as_ref());
                }
                1
            }
        }
    }

    wrap_keyboard_handler! {
        struct PageKeys {
            developer_mode: bool,
            devtools: Arc<DevToolsWindows>,
        }

        impl KeyboardHandler {
            // F12 and Ctrl+Shift+I open DevTools in developer mode; with it off the legacy blocked keys and the DevTools
            // shortcuts are swallowed (D-13). See `key_action`.
            fn on_pre_key_event(
                &self,
                browser: Option<&mut Browser>,
                event: Option<&KeyEvent>,
                _os_event: window::OsEvent<'_>,
                _is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>,
            ) -> ::std::os::raw::c_int {
                let Some(event) = event else { return 0 };
                let ctrl = event.modifiers & CONTROL_DOWN != 0;
                let shift = event.modifiers & SHIFT_DOWN != 0;
                match key_action(self.developer_mode, event.windows_key_code, ctrl, shift) {
                    KeyAction::Pass => 0,
                    KeyAction::Swallow => 1,
                    KeyAction::DevTools => {
                        if event.type_ == KeyEventType::RAWKEYDOWN
                            && let Some(browser) = browser
                        {
                            show_devtools(browser, &self.devtools, None);
                        }
                        1
                    }
                }
            }
        }
    }

    wrap_focus_handler! {
        struct PageFocus;

        impl FocusHandler {
            // A page load must not focus the wallpaper: see `set_focus_answer`.
            fn on_set_focus(&self, browser: Option<&mut Browser>, source: FocusSource) -> ::std::os::raw::c_int {
                let popup = browser.is_some_and(|browser| browser.is_popup() == 1);
                let request = if source == FocusSource::NAVIGATION {
                    FocusRequest::Navigation
                } else {
                    FocusRequest::System
                };
                let answer = set_focus_answer(popup, request);
                tracing::debug!(?request, popup, cancelled = answer == 1, "browser focus request");
                answer
            }

            fn on_got_focus(&self, _browser: Option<&mut Browser>) {
                tracing::debug!("the browser got the focus");
            }
        }
    }

    wrap_permission_handler! {
        struct PagePermissions {
            shared: Arc<Shared>,
        }

        impl PermissionHandler {
            // On macOS every page may ask for the microphone and the camera, whatever its wallpaper type (06-CONTEXT
            // D-61, D-65 (1)): the person's answer to macOS's own question decides, once for each device. A request with
            // a bit of the screen is refused, also beside a device (`media_answer`). Windows keeps CEF's default, which
            // with the Alloy style refuses. The legacy switches that grant without asking never reach this handler
            // (Sucrose drops them on macOS). Permission prompts keep CEF's default on both, which refuses them without
            // any UI.
            fn on_request_media_access_permission(
                &self,
                _browser: Option<&mut Browser>,
                _frame: Option<&mut Frame>,
                _requesting_origin: Option<&CefString>,
                requested_permissions: u32,
                callback: Option<&mut MediaAccessCallback>,
            ) -> ::std::os::raw::c_int {
                if !cfg!(target_os = "macos") {
                    return 0;
                }
                let Some(callback) = callback else { return 0 };
                self.shared.media_request(requested_permissions, callback.clone());
                1
            }
        }
    }

    wrap_jsdialog_handler! {
        struct NoDialogs;

        impl JsdialogHandler {
            // CEF's own dialog on macOS is modal for the whole application and runs inside the pump call: the wallpaper
            // would take no pause, no volume and no Quit until somebody clicked. Suppressed, `alert()` returns at once,
            // `confirm()` answers false and `prompt()` null.
            fn on_jsdialog(
                &self,
                _browser: Option<&mut Browser>,
                _origin_url: Option<&CefString>,
                dialog_type: JsdialogType,
                _message_text: Option<&CefString>,
                _default_prompt_text: Option<&CefString>,
                _callback: Option<&mut JsdialogCallback>,
                suppress_message: Option<&mut ::std::os::raw::c_int>,
            ) -> ::std::os::raw::c_int {
                tracing::debug!(kind = dialog_type.get_raw(), "a page asked for a dialog, which is not shown");
                if let Some(suppress) = suppress_message {
                    *suppress = 1;
                }
                0
            }

            // The page may always be left: a theme change never waits for an answer.
            fn on_before_unload_dialog(
                &self,
                _browser: Option<&mut Browser>,
                _message_text: Option<&CefString>,
                _is_reload: ::std::os::raw::c_int,
                callback: Option<&mut JsdialogCallback>,
            ) -> ::std::os::raw::c_int {
                let Some(callback) = callback else { return 0 };
                callback.cont(1, None);
                1
            }
        }
    }

    wrap_client! {
        struct HostClient {
            life_span: LifeSpanHandler,
            load: LoadHandler,
            menu: ContextMenuHandler,
            keys: KeyboardHandler,
            focus: FocusHandler,
            requests: RequestHandler,
            permissions: PermissionHandler,
        }

        impl Client {
            fn life_span_handler(&self) -> Option<LifeSpanHandler> {
                Some(self.life_span.clone())
            }

            fn load_handler(&self) -> Option<LoadHandler> {
                Some(self.load.clone())
            }

            // The handler keeps nothing, so one is made when CEF asks for it.
            fn download_handler(&self) -> Option<DownloadHandler> {
                Some(NoDownloads::new())
            }

            fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
                Some(self.menu.clone())
            }

            fn keyboard_handler(&self) -> Option<KeyboardHandler> {
                Some(self.keys.clone())
            }

            fn focus_handler(&self) -> Option<FocusHandler> {
                Some(self.focus.clone())
            }

            fn request_handler(&self) -> Option<RequestHandler> {
                Some(self.requests.clone())
            }

            fn permission_handler(&self) -> Option<PermissionHandler> {
                Some(self.permissions.clone())
            }

            // Windows keeps CEF's own dialogs.
            fn jsdialog_handler(&self) -> Option<JsdialogHandler> {
                cfg!(target_os = "macos").then(NoDialogs::new)
            }
        }
    }

    /// A CEF browser embedded in a window of this thread. Create it, pump it and close it on one thread.
    pub struct CefHost {
        browser: Browser,
        pump: Arc<Pump>,
        guard: PumpGuard,
        shared: Arc<Shared>,
        thread: ThreadId,
        /// Held until CEF has shut down: the profile folder is this instance's for as long as CEF may touch it.
        profile: Option<Arc<ProfileLease>>,
        /// Where forwarded input messages go.
        input: window::Input,
        /// What the Heavy step did, until [`CefHost::thaw`] undoes it.
        frozen: Cell<Option<Freeze>>,
        /// Whether the page shows a picture again after the latest Heavy resume.
        repainted: Arc<Repainted>,
        /// The DevTools observer that marks [`CefHost::repainted`], registered at the first Heavy step; `Some(None)`
        /// when CEF refused it.
        observer: RefCell<Option<Option<Registration>>>,
    }

    impl std::fmt::Debug for CefHost {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("CefHost").finish_non_exhaustive()
        }
    }

    impl CefHost {
        /// Initialises CEF on this thread and opens a windowed browser inside the desktop surface `parent` (the window
        /// handle on Windows, the engine view on macOS), showing `url`. On Windows the browser covers `rect` (left, top,
        /// right, bottom; the child sits at 0,0 of its parent); on macOS it is as large as the view. The caller pumps once
        /// ([`CefHost::do_work`]) when this returns: CEF's requests of the start have not woken the macOS loop.
        ///
        /// # Errors
        /// [`CefError::Load`] when CEF's files are missing or do not load, before any CEF call; the other variants for
        /// what CEF or the window system refused.
        pub fn start(parent: u64, rect: [i32; 4], url: &str, start: &CefStart) -> Result<Self, CefError> {
            window::pooled(|| Self::start_in_pool(parent, rect, url, start))
        }

        fn start_in_pool(parent: u64, rect: [i32; 4], url: &str, start: &CefStart) -> Result<Self, CefError> {
            window::load_library()?;
            let paths = window::settings_paths(start)?;
            // CEF requires the API version before any other call.
            let _ = cef::api_hash(cef::sys::CEF_API_VERSION_LAST, 0);
            // A script that runs at document start (the page volume, the time base) must be in place before the page's own
            // scripts run: the browser is made on about:blank, the script is registered with DevTools, and then the page is
            // loaded.
            let script = document_script(start.page_volume, start.document_start_script.as_deref());
            // On macOS, and for such a script, the start below pumps by itself, and the loop does not run before it is over.
            let pumps_itself = cfg!(target_os = "macos") || script.is_some();
            let pump = Arc::new(Pump::new(Arc::clone(&start.wake), !pumps_itself));
            let guard = PumpGuard::default();
            let context_ready = Arc::new(AtomicBool::new(false));
            let shared = Arc::new(Shared {
                closed: AtomicBool::new(false),
                closing: AtomicBool::new(false),
                ready_to_close: AtomicBool::new(false),
                devtools: Arc::default(),
                on_loaded: Arc::clone(&start.on_loaded),
                page_calls: Arc::clone(&start.page_calls),
                skip_blank: AtomicBool::new(false),
                late_script: Mutex::new(None),
                page_volume: Mutex::new(start.page_volume),
                volume_in_page: AtomicBool::new(false),
                captures: Mutex::default(),
                wake: Arc::clone(&start.wake),
            });
            // The persistent profile (primary monitor) or an ephemeral one (D-33); both paths name the same folder, so
            // CEF's process singleton lock and the profile never meet another running instance's.
            let values = settings_values(
                start.profile.as_deref().map(|lease| lease.path.as_path()),
                start.allow_invalid_certificates,
                &start.user_agent,
            )?;
            // The user's switches merged with Sucrose's own: setting keys CEF does not take and names that are not switch
            // names are left out and logged; everything else passes, unknown switches included (D-17).
            let plan = plan_cef_command_line(&start.arguments, &start.sucrose);
            for key in &plan.skipped_settings {
                tracing::info!(key = %key, "cef setting key skipped");
            }
            for (name, error) in &plan.invalid {
                tracing::warn!(name = %name, %error, "a switch name is not valid, the switch is left out");
            }
            tracing::info!(
                switches = %plan.applied.iter().map(Switch::render).collect::<Vec<_>>().join(" "),
                allow_invalid_certificates = values.ignore_certificate_errors,
                user_data_dir = values.user_data_dir.is_some(),
                user_agent = ?values.user_agent,
                "chromium switches"
            );
            let mut app = HostApp::new(
                PumpHandler::new(Arc::clone(&pump), Arc::clone(&context_ready)),
                values.ignore_certificate_errors,
                plan.applied,
                values.user_data_dir.clone(),
            );
            let mut settings = Settings {
                no_sandbox: 1,
                external_message_pump: 1,
                multi_threaded_message_loop: 0,
                windowless_rendering_enabled: 0,
                browser_subprocess_path: CefString::from(paths.browser_subprocess_path.as_str()),
                log_file: CefString::from(utf8(&start.log_file, "log file")?.as_str()),
                locale: CefString::from("en-US"),
                root_cache_path: CefString::from(values.root_cache_path.as_str()),
                cache_path: CefString::from(values.cache_path.as_str()),
                // The legacy CefSettings.UserAgent; an empty value is CEF's own user agent.
                user_agent: CefString::from(values.user_agent.as_str()),
                // The legacy host's PersistSessionCookies; it only takes effect with a cache path.
                persist_session_cookies: 1,
                // 0 leaves the debugging port off (D-13); a port is only set from a DeveloperPort above 0.
                remote_debugging_port: start.sucrose.debugging_port.map_or(0, i32::from),
                ..Settings::default()
            };
            if !paths.framework_dir_path.is_empty() {
                settings.framework_dir_path = CefString::from(paths.framework_dir_path.as_str());
            }
            if !paths.main_bundle_path.is_empty() {
                settings.main_bundle_path = CefString::from(paths.main_bundle_path.as_str());
            }
            let args = Args::new();
            // Not an unsafe call, but it is the one that starts Chromium: it must run on the thread that pumps.
            let initialised = window::keep_signals(|| {
                cef::initialize(
                    Some(args.as_main_args()),
                    Some(&settings),
                    Some(&mut app),
                    std::ptr::null_mut(),
                )
            });
            if initialised != 1 {
                return Err(CefError::Initialize(format!("initialize returned {initialised}")));
            }
            // On macOS CEF makes no browser before its context is ready, which takes the pump (06-PROBE.md, Round C).
            // Windows has it ready when initialize returns.
            let mut step = || {
                window::pooled(|| guard.run(&pump, cef::do_message_loop_work));
                window::start_step();
            };
            if cfg!(target_os = "macos")
                && !wait_until(|| context_ready.load(Ordering::SeqCst), &mut step, CONTEXT_TIMEOUT)
            {
                cef::shutdown();
                return Err(CefError::Initialize(
                    "CEF's context did not get ready in time".to_owned(),
                ));
            }
            // The virtual origin must exist before the first navigation, or the page request goes to the network.
            if !crate::scheme::register(start.roots.clone()) {
                cef::shutdown();
                return Err(CefError::Initialize(
                    "the scheme handler of the virtual origin could not be registered".to_owned(),
                ));
            }
            window::prepare_context();
            let window_info = match window::window_info(parent, rect) {
                Ok(info) => info,
                Err(error) => {
                    cef::shutdown();
                    return Err(error);
                }
            };
            let browser_settings = BrowserSettings {
                // Opaque black until the page paints.
                background_color: 0xFF00_0000,
                ..BrowserSettings::default()
            };
            let mut client = HostClient::new(
                SpanHandler::new(Arc::clone(&shared)),
                PageLoadHandler::new(Arc::clone(&shared)),
                PageMenu::new(start.developer_mode, Arc::clone(&shared.devtools)),
                PageKeys::new(start.developer_mode, Arc::clone(&shared.devtools)),
                PageFocus::new(),
                PageRequests::new(RefererFill::new()),
                PagePermissions::new(Arc::clone(&shared)),
            );
            let first = if script.is_some() { BLANK_PAGE } else { url };
            if script.is_some() {
                shared.skip_blank.store(true, Ordering::SeqCst);
            }
            let browser = browser_host_create_browser_sync(
                Some(&window_info),
                Some(&mut client),
                Some(&CefString::from(first)),
                Some(&browser_settings),
                None,
                None,
            );
            let Some(browser) = browser else {
                cef::shutdown();
                return Err(CefError::CreateBrowser);
            };
            if let Some(script) = script {
                // What the log calls it: the time base alone, as before, or the page volume with whatever follows it.
                let name = if start.page_volume.is_some() {
                    "page volume"
                } else {
                    "time base"
                };
                let asked = Instant::now();
                let outcome = register_document_script(&browser, &script, &mut step);
                let elapsed_ms = asked.elapsed().as_millis();
                match outcome {
                    DocumentStart::InPlace => {
                        tracing::info!(elapsed_ms, "{name} script registered at document start");
                    }
                    DocumentStart::Refused => {
                        tracing::warn!(
                            "DevTools did not take the {name} script; it runs after the page loaded instead"
                        );
                    }
                    DocumentStart::NoAnswer => {
                        tracing::warn!(
                            elapsed_ms,
                            "DevTools did not answer about the {name} script; the page loads all the same and the script \
                             runs after it loaded"
                        );
                    }
                }
                if outcome != DocumentStart::InPlace {
                    // Best effort: the script runs when the page has loaded instead, which offsets the clocks, or
                    // turns the sound down, from then on.
                    *shared.late_script.lock().unwrap_or_else(PoisonError::into_inner) = Some(script);
                }
                if let Some(frame) = browser.main_frame() {
                    frame.load_url(Some(&CefString::from(url)));
                }
            }
            window::show(&browser);
            pump.start_waking();
            Ok(Self {
                browser,
                pump,
                guard,
                shared,
                thread: thread::current().id(),
                profile: start.profile.clone(),
                input: window::Input::default(),
                frozen: Cell::new(None),
                repainted: Arc::new(Repainted::default()),
                observer: RefCell::new(None),
            })
        }

        /// Runs CEF's pending UI-thread work and returns how many milliseconds the pump timer should wait before the
        /// next call. Call it on the surface thread when it is woken and when the pump timer fires.
        pub fn do_work(&self) -> u32 {
            debug_assert_eq!(
                self.thread,
                thread::current().id(),
                "CEF is pumped on the thread that started it"
            );
            window::pooled(|| {
                let delay = self.guard.run(&self.pump, cef::do_message_loop_work);
                self.shared.answer_captures();
                delay
            })
        }

        /// Fits the browser to the surface again after it moved: on Windows to the size of `rect` (left, top, right,
        /// bottom; physical pixels) at 0,0 of its parent, on macOS to the surface's view.
        ///
        /// # Errors
        /// [`CefError::Window`] when the browser's window or view is gone.
        pub fn set_rect(&self, rect: [i32; 4]) -> Result<(), CefError> {
            window::resize(&self.browser, rect)
        }

        /// Hands one input event to the page. On Windows the legacy messages go to Chromium's widget window, with
        /// positions relative to `origin` (the left and top of the wallpaper on the virtual screen), and the wheel through
        /// the browser host, as in the legacy CefSharp engine. On macOS moves and buttons go through the browser host, placed
        /// by the browser's own view; the wheel and a key go to the page's view, a key once that view has the focus.
        pub fn send_input(&self, event: &InputEvent, origin: (i32, i32)) {
            #[cfg(windows)]
            {
                if let InputEvent::Wheel { delta, x, y } = *event {
                    if let Some(host) = self.browser.host() {
                        let at = MouseEvent {
                            x: x.saturating_sub(origin.0),
                            y: y.saturating_sub(origin.1),
                            modifiers: 0,
                        };
                        host.send_mouse_wheel_event(Some(&at), 0, delta);
                    }
                    return;
                }
                for (message, wparam, lparam) in sucrose_platform::input::legacy_messages(event, origin) {
                    self.input.post(&self.browser, message, wparam, lparam);
                }
            }
            #[cfg(target_os = "macos")]
            {
                // The view knows where it is.
                let _ = origin;
                self.input.send(&self.browser, event);
            }
        }

        /// Shows DevTools for this browser in a window of its own: the Portal's Open DevTools button (D-13).
        pub fn open_devtools(&self) {
            show_devtools(&self.browser, &self.shared.devtools, None);
        }

        /// Mutes or unmutes the audio of this browser (`CefBrowserHost::SetAudioMuted`): a mute that belongs to the page
        /// and ends with it, never to a session of the executable (D-045).
        pub fn set_audio_muted(&self, muted: bool) {
            if let Some(host) = self.browser.host() {
                host.set_audio_muted(i32::from(muted));
            }
        }

        /// Sets the level (0..=100) of a page that applies the volume itself ([`CefStart::page_volume`]) and passes it to
        /// the page at once; a page that loads later gets it when it has loaded. `true` when a page has loaded that runs
        /// the page volume script, so that the level is applied. `false`, and nothing happens, for a browser that does not
        /// apply the volume in the page.
        pub fn set_page_volume(&self, level: u8) -> bool {
            {
                let mut held = self.shared.page_volume.lock().unwrap_or_else(PoisonError::into_inner);
                if held.is_none() {
                    return false;
                }
                *held = Some(level);
            }
            self.execute_script(&pages::page_volume_script(level));
            let applied = self.shared.volume_in_page.load(Ordering::SeqCst);
            if !applied {
                tracing::debug!(level, "no page has loaded yet, it gets the page volume then");
            }
            applied
        }

        /// Runs a script in the main frame, as the page calls do (the in-page pause). The page gets no host object and no
        /// message channel: the script string is all it receives.
        pub fn execute_script(&self, script: &str) {
            if let Some(frame) = self.browser.main_frame() {
                frame.execute_java_script(
                    Some(&CefString::from(script)),
                    Some(&CefString::from("sucrose://page-call")),
                    0,
                );
            }
        }

        /// The Heavy step of a pause (D-044): hides the browser (on Windows its window with Chromium's widget in it) and
        /// freezes the page lifecycle over the in-process DevTools protocol (`Page.setWebLifecycleState`); when CEF
        /// refuses that, the page's CPU is throttled instead (`Emulation.setCPUThrottlingRate`). The surface holds the
        /// picture meanwhile. A page that is frozen already stays as it is.
        pub fn freeze(&self) -> Freeze {
            if let Some(done) = self.frozen.get() {
                return done;
            }
            self.observe_frames();
            self.repainted.clear();
            window::set_shown(&self.browser, false);
            let done = if call_dev_tools(
                &self.browser,
                "Page.setWebLifecycleState",
                "state",
                &Param::Text("frozen"),
            ) {
                Freeze::Lifecycle
            } else if call_dev_tools(
                &self.browser,
                "Emulation.setCPUThrottlingRate",
                "rate",
                &Param::Number(THROTTLE_RATE),
            ) {
                Freeze::Throttled
            } else {
                Freeze::HiddenOnly
            };
            self.frozen.set(Some(done));
            done
        }

        /// Undoes [`CefHost::freeze`]: the lifecycle is active again (or the throttle off), then the browser is shown
        /// again without activating it, which makes the page visible again. Nothing happens for
        /// a page that is not frozen.
        pub fn thaw(&self) -> Option<Freeze> {
            let done = self.frozen.take()?;
            match done {
                Freeze::Lifecycle => {
                    call_dev_tools(
                        &self.browser,
                        "Page.setWebLifecycleState",
                        "state",
                        &Param::Text("active"),
                    );
                }
                Freeze::Throttled => {
                    call_dev_tools(
                        &self.browser,
                        "Emulation.setCPUThrottlingRate",
                        "rate",
                        &Param::Number(1),
                    );
                }
                Freeze::HiddenOnly => {}
            }
            window::set_shown(&self.browser, true);
            let id = if self.observe_frames() {
                ask_for_frames(&self.browser)
            } else {
                0
            };
            if id == 0 {
                tracing::debug!("the page's frames after the resume cannot be awaited, the held frame goes at once");
            }
            self.repainted.wait_for(id);
            Some(done)
        }

        /// Whether the page shows a picture again after the latest Heavy resume, shared with the engine handle.
        pub fn repainted(&self) -> Arc<Repainted> {
            Arc::clone(&self.repainted)
        }

        /// Registers [`FramesObserver`] once; `true` while it is registered.
        fn observe_frames(&self) -> bool {
            let mut observer = self.observer.borrow_mut();
            let registration = observer.get_or_insert_with(|| {
                let registration = self.browser.host().and_then(|host| {
                    host.add_dev_tools_message_observer(Some(&mut FramesObserver::new(Arc::clone(&self.repainted))))
                });
                if registration.is_none() {
                    tracing::warn!(
                        "CEF refused the DevTools observer, a Heavy resume cannot wait for the page's frames"
                    );
                }
                registration
            });
            registration.is_some()
        }

        /// Shows another address in the same browser (the Portal's Use between two Web themes).
        pub fn navigate(&self, url: &str) {
            if let Some(frame) = self.browser.main_frame() {
                frame.load_url(Some(&CefString::from(url)));
            }
        }

        /// Closes the browser, pumps until it is gone and shuts CEF down. Call it before the surface is dropped. An open
        /// DevTools window closes first (see [`close_step`]).
        ///
        /// CEF never gets to send its own close message (see `do_close_answer`): once it is ready (`DoClose`), or
        /// after [`super::FORCED_TEAR_DOWN_AFTER`] without that, the browser window is destroyed here (on macOS the view
        /// leaves the surface), and CEF ends the browser with `OnBeforeClose`.
        pub fn close(self) {
            let Self {
                browser,
                pump,
                guard,
                shared,
                profile,
                observer,
                ..
            } = self;
            // A CEF reference: it goes before the browser closes.
            drop(observer);
            // A page that is gone leaves no request waiting: each is refused while its browser is still there.
            let waiting = shared.captures().close();
            window::pooled(|| waiting.into_iter().for_each(Answered::send));
            let started = Instant::now();
            let devtools = shared.devtools.open();
            if devtools > 0 {
                tracing::info!(windows = devtools, "DevTools is open and closes before the CEF browser");
                window::pooled(|| shared.devtools.close());
            }
            let mut asked = false;
            let mut torn_down = false;
            let mut window_waited_for = false;
            loop {
                if devtools > 0 && !window_waited_for && shared.devtools.only_windows() {
                    window_waited_for = true;
                    tracing::info!("the page of DevTools is gone, its window still closes");
                }
                let progress = CloseProgress {
                    devtools: shared.devtools.open(),
                    asked,
                    ready: shared.ready_to_close.load(Ordering::SeqCst),
                    torn_down,
                    closed: shared.closed.load(Ordering::SeqCst),
                };
                match close_step(progress, started.elapsed()) {
                    CloseStep::CloseBrowser => {
                        if progress.devtools > 0 {
                            tracing::warn!("DevTools did not close in time, the CEF browser closes before it");
                        } else if devtools > 0 {
                            tracing::info!(elapsed_ms = started.elapsed().as_millis(), "DevTools closed");
                        }
                        // Before CloseBrowser: CEF may ask DoClose from inside it.
                        shared.closing.store(true, Ordering::SeqCst);
                        if let Some(host) = browser.host() {
                            window::pooled(|| host.close_browser(1));
                        }
                        asked = true;
                    }
                    CloseStep::Done => {
                        tracing::info!(elapsed_ms = started.elapsed().as_millis(), "the CEF browser closed");
                        break;
                    }
                    CloseStep::GiveUp => {
                        tracing::warn!(
                            closed = progress.closed,
                            devtools = progress.devtools,
                            "the CEF browser did not close in time, CEF shuts down anyway"
                        );
                        break;
                    }
                    CloseStep::TearDown => {
                        if !progress.ready {
                            tracing::warn!("CEF was not ready to close the browser in time, its window is destroyed");
                        }
                        window::destroy(&browser);
                        torn_down = true;
                    }
                    CloseStep::Pump => {
                        window::pooled(|| guard.run(&pump, cef::do_message_loop_work));
                        window::wait_step();
                    }
                }
            }
            // Every CEF reference goes before shutdown.
            shared.devtools.forget();
            drop(browser);
            cef::shutdown();
            // The profile folder is free for the next instance only once CEF no longer writes to it.
            drop(profile);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn shared() -> Arc<Shared> {
            Arc::new(Shared {
                closed: AtomicBool::new(false),
                closing: AtomicBool::new(false),
                ready_to_close: AtomicBool::new(false),
                devtools: Arc::default(),
                on_loaded: Arc::new(|_, _| {}),
                page_calls: Arc::new(|_, _| Vec::new()),
                skip_blank: AtomicBool::new(false),
                late_script: Mutex::new(None),
                page_volume: Mutex::new(None),
                volume_in_page: AtomicBool::new(false),
                captures: Mutex::default(),
                wake: Arc::new(|| {}),
            })
        }

        #[test]
        fn the_media_bits_are_the_ones_of_cef() {
            use crate::browser::{
                DESKTOP_AUDIO_CAPTURE, DESKTOP_VIDEO_CAPTURE, DEVICE_AUDIO_CAPTURE, DEVICE_VIDEO_CAPTURE,
            };

            for (ours, theirs) in [
                (DEVICE_AUDIO_CAPTURE, MediaAccessPermissionTypes::DEVICE_AUDIO_CAPTURE),
                (DEVICE_VIDEO_CAPTURE, MediaAccessPermissionTypes::DEVICE_VIDEO_CAPTURE),
                (DESKTOP_AUDIO_CAPTURE, MediaAccessPermissionTypes::DESKTOP_AUDIO_CAPTURE),
                (DESKTOP_VIDEO_CAPTURE, MediaAccessPermissionTypes::DESKTOP_VIDEO_CAPTURE),
            ] {
                // A number of another sign on Windows.
                assert_eq!(i64::from(ours), i64::from(theirs.get_raw()));
            }
        }

        // Called through the handler's C function table, as CEF calls it; no CEF code runs.
        #[test]
        fn the_life_span_handler_never_lets_cef_close_the_desktop_window() {
            let shared = shared();
            let handler = SpanHandler::new(Arc::clone(&shared));

            assert_eq!(
                handler.do_close(None),
                1,
                "a window.close() from the page sends nothing to the shell"
            );
            assert!(
                !shared.ready_to_close.load(Ordering::SeqCst),
                "and the wallpaper stays open"
            );

            shared.closing.store(true, Ordering::SeqCst);
            assert_eq!(
                handler.do_close(None),
                1,
                "Sucrose's own close sends nothing to the shell either"
            );
            assert!(
                shared.ready_to_close.load(Ordering::SeqCst),
                "the close loop may destroy the browser window now"
            );

            handler.on_before_close(None);
            assert!(shared.closed.load(Ordering::SeqCst));
        }

        // Called through the handler's C function table, as CEF calls it.
        #[test]
        fn the_observer_of_the_start_keeps_whether_devtools_took_a_call() {
            let answers = Arc::new(Answers::default());
            let observer = AnswersObserver::new(Arc::clone(&answers));

            observer.on_dev_tools_method_result(None, 1, 1, None);
            assert_eq!(answers.taken([1, 2]), None);
            observer.on_dev_tools_method_result(None, 2, 1, None);
            assert_eq!(answers.taken([1, 2]), Some(true));
            observer.on_dev_tools_method_result(None, 3, 0, None);
            assert_eq!(answers.taken([1, 3]), Some(false));
        }

        /// Browsers made as CEF makes them, counted objects with a table of functions; no CEF code runs. Not on 32-bit
        /// Windows, whose bindings have another calling convention: the handlers are the same code there.
        #[cfg(not(all(windows, target_arch = "x86")))]
        mod browsers {
            use cef::{
                rc::{ConvertReturnValue as _, RcImpl},
                sys::{_cef_browser_host_t, _cef_browser_t},
            };

            use super::*;

            /// How the hosts of the browsers were asked to close: the id of each and whether it was forced.
            pub(super) type Asked = Arc<Mutex<Vec<(i32, i32)>>>;

            #[derive(Clone)]
            struct Made {
                id: i32,
                asked: Asked,
            }

            unsafe extern "C" fn identifier(browser: *mut _cef_browser_t) -> ::std::os::raw::c_int {
                RcImpl::<_cef_browser_t, Made>::get(browser).interface.id
            }

            unsafe extern "C" fn host(browser: *mut _cef_browser_t) -> *mut _cef_browser_host_t {
                let made = RcImpl::<_cef_browser_t, Made>::get(browser).interface.clone();
                // SAFETY: a table of optional function pointers and a size, for all of which zero is a value.
                let mut table: _cef_browser_host_t = unsafe { std::mem::zeroed() };
                table.close_browser = Some(close_browser);
                // The caller owns its one reference.
                RcImpl::new(table, made).cast()
            }

            unsafe extern "C" fn close_browser(host: *mut _cef_browser_host_t, force: ::std::os::raw::c_int) {
                let made = &RcImpl::<_cef_browser_host_t, Made>::get(host).interface;
                made.asked
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push((made.id, force));
            }

            /// The browser `id`, whose host notes in `asked` that it was asked to close.
            pub(super) fn made(id: i32, asked: &Asked) -> Browser {
                // SAFETY: a table of optional function pointers and a size, for all of which zero is a value.
                let mut table: _cef_browser_t = unsafe { std::mem::zeroed() };
                table.get_identifier = Some(identifier);
                table.get_host = Some(host);
                let asked = Arc::clone(asked);
                // The wrapper owns the one reference.
                RcImpl::new(table, Made { id, asked })
                    .cast::<_cef_browser_t>()
                    .wrap_result()
            }
        }

        // Called through the handler's C function table, as CEF calls it.
        #[cfg(not(all(windows, target_arch = "x86")))]
        #[test]
        fn every_open_devtools_window_is_asked_to_close_and_let_go() {
            let asked = browsers::Asked::default();
            let windows = Arc::<DevToolsWindows>::default();
            // One client for each window, as `show_devtools` makes them: DevTools of the page and DevTools of a popup.
            let handler = || {
                DevToolsClient::new(DevToolsSpan::new(Arc::clone(&windows)))
                    .life_span_handler()
                    .expect("the DevTools window is watched")
            };
            let (page, popup) = (handler(), handler());
            let [mut first, mut second, mut third] = [1, 2, 3].map(|id| browsers::made(id, &asked));
            page.on_after_created(Some(&mut first));
            popup.on_after_created(Some(&mut second));
            // DevTools on DevTools: CEF hands the new window the client of the one it inspects.
            popup.on_after_created(Some(&mut third));
            assert_eq!(windows.open(), 3);
            assert_eq!(popup.do_close(None), 0, "a window of its own closes as CEF does it");

            page.on_before_close(Some(&mut first));
            assert_eq!(windows.open(), 2, "somebody closed the first one");
            windows.close();
            assert_eq!(
                *asked.lock().unwrap_or_else(PoisonError::into_inner),
                [(2, 0), (3, 0)],
                "both that are open are asked, and their pages may still be left in order"
            );
            assert_eq!(windows.open(), 2, "a window counts until its page is gone");

            popup.on_before_close(Some(&mut second));
            assert_eq!(windows.open(), 1);
            windows.forget();
            assert_eq!(windows.open(), 0);
            drop((first, second, third));
            assert_eq!(
                Arc::strong_count(&asked),
                1,
                "no reference to a browser is left when CEF shuts down"
            );
        }

        #[test]
        fn a_dialog_of_a_page_is_suppressed_and_only_macos_has_the_handler() {
            let handler = NoDialogs::new();

            for kind in [JsdialogType::ALERT, JsdialogType::CONFIRM, JsdialogType::PROMPT] {
                let mut suppress = 0;
                let handled = handler.on_jsdialog(None, None, kind, None, None, None, Some(&mut suppress));
                assert_eq!(
                    (handled, suppress),
                    (0, 1),
                    "CEF ends the process for a dialog that is both handled and suppressed"
                );
            }
            let client = HostClient::new(
                SpanHandler::new(shared()),
                PageLoadHandler::new(shared()),
                PageMenu::new(false, Arc::default()),
                PageKeys::new(false, Arc::default()),
                PageFocus::new(),
                PageRequests::new(RefererFill::new()),
                PagePermissions::new(shared()),
            );
            assert_eq!(client.jsdialog_handler().is_some(), cfg!(target_os = "macos"));
        }

        // Not on 32-bit Windows, whose bindings have another calling convention: the handler is the same code there.
        #[cfg(not(all(windows, target_arch = "x86")))]
        #[test]
        fn a_page_that_wants_to_ask_before_it_is_left_is_left_at_once() {
            use cef::{
                rc::{ConvertReturnValue as _, RcImpl},
                sys::{_cef_jsdialog_callback_t, cef_string_t},
            };

            static CONTINUED: Mutex<Vec<(i32, bool)>> = Mutex::new(Vec::new());

            unsafe extern "C" fn continued(
                _callback: *mut _cef_jsdialog_callback_t,
                success: ::std::os::raw::c_int,
                user_input: *const cef_string_t,
            ) {
                CONTINUED
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push((success, user_input.is_null()));
            }

            // SAFETY: a table of optional function pointers and a size, for all of which zero is a value.
            let mut table: _cef_jsdialog_callback_t = unsafe { std::mem::zeroed() };
            table.cont = Some(continued);
            // A counted object as CEF makes one; the wrapper owns its one reference.
            let raw = RcImpl::new(table, ()).cast::<_cef_jsdialog_callback_t>();
            let mut callback: JsdialogCallback = raw.wrap_result();

            let handled = NoDialogs::new().on_before_unload_dialog(None, None, 0, Some(&mut callback));

            assert_eq!(handled, 1);
            assert_eq!(
                *CONTINUED.lock().unwrap_or_else(PoisonError::into_inner),
                [(1, true)],
                "the page is left, without a text"
            );
        }
    }
}

/// Targets without a CEF host (other systems than Windows and macOS, and other processors): starting reports
/// [`CefError::Unsupported`].
#[cfg(not(has_cef))]
mod imp {
    use super::{CefError, CefStart, Freeze, InputEvent, MAX_PUMP_DELAY_MS, Repainted};

    /// Placeholder: no CEF host on this target.
    #[derive(Debug)]
    pub struct CefHost;

    impl CefHost {
        /// Always fails: there is no CEF host on this target.
        pub fn start(_parent: u64, _rect: [i32; 4], _url: &str, _start: &CefStart) -> Result<Self, CefError> {
            Err(CefError::Unsupported)
        }

        /// Does nothing.
        pub fn do_work(&self) -> u32 {
            MAX_PUMP_DELAY_MS
        }

        /// Does nothing.
        pub fn set_rect(&self, _rect: [i32; 4]) -> Result<(), CefError> {
            Err(CefError::Unsupported)
        }

        /// Does nothing.
        pub fn open_devtools(&self) {}

        /// Does nothing: there is no browser.
        pub fn set_audio_muted(&self, _muted: bool) {}

        /// Does nothing: there is no browser.
        pub fn send_input(&self, _event: &InputEvent, _origin: (i32, i32)) {}

        /// Does nothing.
        pub fn set_page_volume(&self, _level: u8) -> bool {
            false
        }

        pub fn execute_script(&self, _script: &str) {}

        /// Does nothing: there is no browser to freeze.
        pub fn freeze(&self) -> Freeze {
            Freeze::HiddenOnly
        }

        /// Does nothing.
        pub fn thaw(&self) -> Option<Freeze> {
            None
        }

        /// A page that is never hidden: it always shows its picture.
        pub fn repainted(&self) -> std::sync::Arc<Repainted> {
            std::sync::Arc::default()
        }

        /// Does nothing.
        pub fn navigate(&self, _url: &str) {}

        /// Does nothing.
        pub fn close(self) {}
    }
}

pub use imp::CefHost;

#[cfg(test)]
mod tests {
    use super::*;

    const GRANTED: Option<PermissionState> = Some(PermissionState::Granted);
    const DENIED: Option<PermissionState> = Some(PermissionState::Denied);
    const NOT_ASKED: Option<PermissionState> = Some(PermissionState::NotAsked);
    const MIC: u32 = DEVICE_AUDIO_CAPTURE;
    const CAM: u32 = DEVICE_VIDEO_CAPTURE;

    #[test]
    fn a_media_request_is_answered_by_its_bits_and_the_permissions() {
        // The screen is never given, alone, beside a device and with both devices allowed.
        for desktop in [DESKTOP_AUDIO_CAPTURE, DESKTOP_VIDEO_CAPTURE] {
            for requested in [desktop, desktop | MIC, desktop | CAM, desktop | MIC | CAM] {
                for state in [GRANTED, NOT_ASKED] {
                    assert_eq!(
                        media_answer(requested, state, state),
                        MediaAnswer::Refuse,
                        "{requested}"
                    );
                }
            }
        }
        // Nothing asked for, and a bit nobody knows.
        for requested in [0, 1 << 4, MIC | 1 << 4, 1 << 31] {
            assert_eq!(
                media_answer(requested, GRANTED, GRANTED),
                MediaAnswer::Refuse,
                "{requested}"
            );
        }
        // Both allowed: exactly what was asked for.
        for requested in [MIC, CAM, MIC | CAM] {
            assert_eq!(media_answer(requested, GRANTED, GRANTED), MediaAnswer::Grant(requested));
        }
        // A device that is not asked for does not count.
        assert_eq!(media_answer(MIC, GRANTED, DENIED), MediaAnswer::Grant(MIC));
        assert_eq!(media_answer(CAM, DENIED, GRANTED), MediaAnswer::Grant(CAM));
        // One refused device refuses the whole request, before anybody is asked about the other.
        for (microphone, camera) in [
            (DENIED, NOT_ASKED),
            (NOT_ASKED, DENIED),
            (DENIED, GRANTED),
            (GRANTED, DENIED),
        ] {
            assert_eq!(media_answer(MIC | CAM, microphone, camera), MediaAnswer::Refuse);
        }
        // Not asked yet: the devices to ask about.
        assert_eq!(
            media_answer(MIC, NOT_ASKED, GRANTED),
            MediaAnswer::Ask(vec![Permission::Microphone])
        );
        assert_eq!(
            media_answer(CAM, GRANTED, NOT_ASKED),
            MediaAnswer::Ask(vec![Permission::Camera])
        );
        assert_eq!(
            media_answer(MIC | CAM, NOT_ASKED, NOT_ASKED),
            MediaAnswer::Ask(vec![Permission::Microphone, Permission::Camera])
        );
        assert_eq!(
            media_answer(MIC | CAM, GRANTED, NOT_ASKED),
            MediaAnswer::Ask(vec![Permission::Camera])
        );
        // No answer from macOS.
        assert_eq!(media_answer(MIC, None, GRANTED), MediaAnswer::Refuse);
        assert_eq!(media_answer(MIC | CAM, NOT_ASKED, None), MediaAnswer::Refuse);
    }

    /// What the fake replies were told, by their names: the bits, or `None` for a refusal.
    type Told = std::rc::Rc<std::cell::RefCell<Vec<(&'static str, Option<u32>)>>>;

    struct FakeReply {
        name: &'static str,
        told: Told,
    }

    impl MediaReply for FakeReply {
        fn allow(&self, bits: u32) {
            self.told.borrow_mut().push((self.name, Some(bits)));
        }

        fn refuse(&self) {
            self.told.borrow_mut().push((self.name, None));
        }
    }

    /// A list of requests over fake replies, with the questions it asked macOS and what takes their answers.
    #[derive(Default)]
    struct Asking {
        requests: CaptureRequests<FakeReply>,
        told: Told,
        asked: Vec<Permission>,
        answers: Vec<Box<dyn FnOnce(bool) + Send>>,
    }

    impl Asking {
        fn add(
            &mut self,
            name: &'static str,
            requested: u32,
            microphone: Option<PermissionState>,
            camera: Option<PermissionState>,
        ) {
            let reply = FakeReply {
                name,
                told: self.told.clone(),
            };
            let taken = self.requests.add(requested, reply, microphone, camera);
            if let Some(answered) = taken.answered {
                answered.send();
            }
            for device in taken.ask {
                self.asked.push(device);
                self.answers.push(self.requests.hearer(device));
            }
        }

        /// macOS answers the question number `question`, on a thread of its own.
        fn macos_says(&mut self, question: usize, yes: bool) {
            let heard = std::mem::replace(&mut self.answers[question], Box::new(|_| {}));
            std::thread::spawn(move || heard(yes))
                .join()
                .expect("the answer is taken");
        }

        fn answer(&mut self, microphone: Option<PermissionState>, camera: Option<PermissionState>) {
            for answered in self.requests.answer(microphone, camera) {
                answered.send();
            }
        }

        fn told(&self) -> Vec<(&'static str, Option<u32>)> {
            self.told.borrow().clone()
        }
    }

    #[test]
    fn two_requests_before_the_answer_ask_once_and_both_are_answered() {
        // Yes, where macOS's state follows the answer.
        let mut asking = Asking::default();
        asking.add("first", MIC, NOT_ASKED, NOT_ASKED);
        asking.add("second", MIC | CAM, NOT_ASKED, NOT_ASKED);
        assert_eq!(
            asking.asked,
            [Permission::Microphone, Permission::Camera],
            "each device once"
        );
        asking.answer(NOT_ASKED, NOT_ASKED);
        assert_eq!(asking.told(), [], "the question is open");
        assert!(asking.requests.waiting());
        asking.macos_says(0, true);
        asking.answer(GRANTED, NOT_ASKED);
        assert_eq!(asking.told(), [("first", Some(MIC))]);
        asking.macos_says(1, true);
        asking.answer(GRANTED, GRANTED);
        assert_eq!(asking.told(), [("first", Some(MIC)), ("second", Some(MIC | CAM))]);
        assert!(!asking.requests.waiting());

        // No, with the state refused.
        let mut asking = Asking::default();
        asking.add("first", MIC, NOT_ASKED, GRANTED);
        asking.add("second", MIC | CAM, NOT_ASKED, GRANTED);
        asking.macos_says(0, false);
        asking.answer(DENIED, GRANTED);
        assert_eq!(asking.told(), [("first", None), ("second", None)]);

        // A program without a usage text hears "no" and its state stays as it was.
        let mut asking = Asking::default();
        asking.add("first", MIC, NOT_ASKED, NOT_ASKED);
        asking.add("second", MIC | CAM, NOT_ASKED, NOT_ASKED);
        asking.macos_says(0, false);
        asking.answer(NOT_ASKED, NOT_ASKED);
        assert_eq!(asking.told(), [("first", None), ("second", None)]);
        asking.add("third", MIC, NOT_ASKED, NOT_ASKED);
        assert_eq!(
            asking.told(),
            [("first", None), ("second", None), ("third", None)],
            "what macOS said holds"
        );
        assert_eq!(
            asking.asked,
            [Permission::Microphone, Permission::Camera],
            "nobody is asked again"
        );

        // A "yes" that macOS's state does not follow yet holds too, and asks nobody again.
        let mut asking = Asking::default();
        asking.add("first", CAM, GRANTED, NOT_ASKED);
        asking.macos_says(0, true);
        asking.answer(GRANTED, NOT_ASKED);
        asking.add("second", CAM, GRANTED, NOT_ASKED);
        assert_eq!(asking.told(), [("first", Some(CAM)), ("second", Some(CAM))]);
        assert_eq!(asking.asked, [Permission::Camera]);
        // A permission taken back counts more than the earlier word.
        asking.add("third", CAM, GRANTED, DENIED);
        assert_eq!(asking.told().last(), Some(&("third", None)));
    }

    #[test]
    fn a_closed_page_leaves_no_request_waiting() {
        let mut asking = Asking::default();
        asking.add("first", MIC, NOT_ASKED, NOT_ASKED);
        asking.add("second", CAM, NOT_ASKED, NOT_ASKED);
        for answered in asking.requests.close() {
            answered.send();
        }
        assert_eq!(asking.told(), [("first", None), ("second", None)]);
        assert!(!asking.requests.waiting());

        // The answer that comes later reaches nobody.
        asking.macos_says(0, true);
        asking.macos_says(1, true);
        asking.answer(GRANTED, GRANTED);
        assert!(asking.requests.close().is_empty());
        assert_eq!(asking.told(), [("first", None), ("second", None)]);

        // A request that arrives while the browser closes is refused at once and asks nobody.
        asking.add("late", MIC, NOT_ASKED, NOT_ASKED);
        assert_eq!(asking.told().last(), Some(&("late", None)));
        assert!(!asking.requests.waiting());
        assert_eq!(asking.asked, [Permission::Microphone, Permission::Camera]);
    }

    #[test]
    fn a_resumed_page_shows_its_picture_once_its_frames_were_answered() {
        let repainted = Repainted::default();
        assert!(repainted.shown(), "a page that was never hidden shows its picture");
        repainted.clear();
        assert!(!repainted.shown(), "a hidden page shows nothing of its own");
        repainted.wait_for(7);
        assert!(!repainted.shown(), "shown again, its frames are not there yet");
        assert!(!repainted.answered(6));
        assert!(
            !repainted.shown(),
            "another DevTools answer says nothing about the frames"
        );
        assert!(!repainted.answered(0));
        assert!(!repainted.shown());
        assert!(repainted.answered(7));
        assert!(repainted.shown(), "the evaluation that waited for two frames answered");
        assert!(!repainted.answered(7), "an answer counts once");
        repainted.clear();
        assert!(!repainted.answered(7));
        assert!(
            !repainted.shown(),
            "a late answer of an earlier resume does not count for the next hide"
        );
    }

    #[test]
    fn a_page_whose_frames_cannot_be_asked_for_counts_as_shown() {
        let repainted = Repainted::default();
        repainted.clear();
        repainted.wait_for(0);
        assert!(
            repainted.shown(),
            "without an answer to wait for, the held frame must not wait for one"
        );
    }

    #[test]
    fn the_browser_fills_the_rectangle_and_is_never_empty() {
        assert_eq!(browser_size([-1920, 0, 0, 1080]), (1920, 1080));
        assert_eq!(browser_size([10, 10, 10, 10]), (1, 1));
        assert_eq!(browser_size([5, 5, 0, 0]), (1, 1));
    }

    #[test]
    fn profile_folder_is_both_cache_roots_and_no_profile_is_in_memory() {
        let folder = std::env::temp_dir().join("sucrose-profile-paths");

        let (root, cache) = profile_paths(Some(&folder)).expect("an absolute folder");
        let none = profile_paths(None).expect("no folder");

        assert_eq!(root, cache);
        assert_eq!(Path::new(&root), folder);
        assert_eq!(none, (String::new(), String::new()), "empty paths are in-memory caches");
    }

    #[test]
    fn certificate_errors_are_ignored_only_when_invalid_certificates_are_allowed() {
        let folder = std::env::temp_dir().join("sucrose-certificate-settings");

        let validating = settings_values(Some(&folder), false, "").expect("validating");
        let allowing = settings_values(Some(&folder), true, "").expect("allowing");
        let in_memory = settings_values(None, false, "").expect("in memory");

        assert!(
            !validating.ignore_certificate_errors,
            "certificates are validated by default (D-12)"
        );
        assert!(
            allowing.ignore_certificate_errors,
            "Allow invalid certificates turns the switch on"
        );
        assert!(!in_memory.ignore_certificate_errors);
        assert_eq!(
            allowing.root_cache_path, validating.root_cache_path,
            "the choice does not move the profile"
        );
        assert_eq!(IGNORE_CERTIFICATE_ERRORS_SWITCH, "ignore-certificate-errors");
    }

    #[test]
    fn the_user_agent_of_the_job_is_what_cef_gets_and_empty_keeps_cefs_own() {
        let folder = std::env::temp_dir().join("sucrose-user-agent-settings");

        let probe = settings_values(Some(&folder), false, "Probe/1").expect("a user agent");
        let own = settings_values(None, false, "").expect("none");

        assert_eq!(probe.user_agent, "Probe/1");
        assert_eq!(own.user_agent, "", "an empty value is CEF's own user agent");
    }

    #[test]
    fn the_profile_folder_is_also_the_user_data_dir_and_in_memory_caches_have_none() {
        let folder = std::env::temp_dir().join("sucrose-user-data-dir");

        let persistent = settings_values(Some(&folder), false, "").expect("a folder");
        let in_memory = settings_values(None, false, "").expect("in memory");

        assert_eq!(
            persistent.user_data_dir.as_deref(),
            Some(persistent.root_cache_path.as_str()),
            "the switch names the folder CEF already uses, so Chrome keeps --disable-web-security and nothing moves"
        );
        assert_eq!(in_memory.user_data_dir, None, "no folder, no switch");
        assert_eq!(USER_DATA_DIR_SWITCH, "user-data-dir");
    }

    #[test]
    fn profile_folder_is_made_absolute_for_cef() {
        let (root, _) = profile_paths(Some(Path::new("Web").join("Cef").as_path())).expect("a relative folder");

        assert!(Path::new(&root).is_absolute(), "{root}");
        assert!(Path::new(&root).ends_with(Path::new("Web").join("Cef")), "{root}");
    }

    #[test]
    fn the_wallpaper_browser_never_lets_cef_send_its_close_message() {
        assert_eq!(
            do_close_answer(false),
            1,
            "CEF's default would post WM_CLOSE to Progman (Shut Down Windows)"
        );
        assert_eq!(
            do_close_answer(true),
            0,
            "a popup of the page is a top-level window of its own and closes the standard way"
        );
    }

    #[test]
    fn a_page_load_never_focuses_the_wallpaper_browser() {
        assert_eq!(
            set_focus_answer(false, FocusRequest::Navigation),
            1,
            "CEF's default would focus the widget and activate Progman, the shell's window, at every page load"
        );
        assert_eq!(
            set_focus_answer(false, FocusRequest::System),
            0,
            "an explicit focus of the browser stays allowed"
        );
        assert_eq!(
            set_focus_answer(true, FocusRequest::Navigation),
            0,
            "a popup of the page is a window of its own and keeps CEF's default"
        );
        assert_eq!(set_focus_answer(true, FocusRequest::System), 0);
    }

    // The state run 53119116036 crashed in: CEF had said `OnBeforeClose`, and the window was still there.
    #[test]
    fn a_devtools_window_is_open_until_its_page_and_its_window_are_gone() {
        assert!(devtools_open(true, None));
        assert!(devtools_open(true, Some(false)));
        assert!(
            devtools_open(true, Some(true)),
            "the window can go first, CEF still holds the browser then"
        );
        assert!(
            devtools_open(false, Some(false)),
            "the window outlives its page and has Chrome's Browser with it"
        );
        assert!(!devtools_open(false, Some(true)));
        assert!(
            !devtools_open(false, None),
            "nobody watches the window: the page alone counts"
        );
    }

    #[test]
    fn the_close_waits_for_an_open_devtools_window_before_the_browser_and_before_the_shutdown() {
        let none = CloseProgress::default();
        assert_eq!(
            close_step(none, Duration::ZERO),
            CloseStep::CloseBrowser,
            "without DevTools the browser is closed at once"
        );

        let open = CloseProgress { devtools: 1, ..none };
        let just_before = DEVTOOLS_CLOSE_TIMEOUT - Duration::from_millis(1);
        assert_eq!(close_step(open, Duration::ZERO), CloseStep::Pump);
        assert_eq!(close_step(open, just_before), CloseStep::Pump);
        assert_eq!(
            close_step(open, DEVTOOLS_CLOSE_TIMEOUT),
            CloseStep::CloseBrowser,
            "a DevTools window that stays does not keep the wallpaper"
        );

        let gone = CloseProgress {
            asked: true,
            ready: true,
            torn_down: true,
            closed: true,
            ..open
        };
        assert_eq!(
            close_step(gone, FORCED_TEAR_DOWN_AFTER),
            CloseStep::Pump,
            "the browser is gone, but CEF would shut down over the DevTools window"
        );
        assert_eq!(close_step(gone, CLOSE_TIMEOUT), CloseStep::GiveUp);
        assert_eq!(
            close_step(CloseProgress { devtools: 0, ..gone }, FORCED_TEAR_DOWN_AFTER),
            CloseStep::Done
        );
        assert_eq!(
            close_step(
                CloseProgress {
                    torn_down: false,
                    ..gone
                },
                FORCED_TEAR_DOWN_AFTER
            ),
            CloseStep::Pump,
            "a browser that is gone has no window to destroy"
        );
        // The time DevTools may take leaves the browser its own.
        assert!(DEVTOOLS_CLOSE_TIMEOUT < FORCED_TEAR_DOWN_AFTER);
    }

    /// A close without DevTools that CEF was asked for: whether the browser is closed, CEF is ready and the window destroyed.
    fn asked(closed: bool, ready: bool, torn_down: bool) -> CloseProgress {
        CloseProgress {
            devtools: 0,
            asked: true,
            ready,
            torn_down,
            closed,
        }
    }

    #[test]
    fn the_close_destroys_the_browser_window_once_cef_is_ready() {
        let soon = Duration::from_millis(20);
        assert_eq!(close_step(asked(false, true, false), soon), CloseStep::TearDown);
        assert_eq!(
            close_step(asked(false, true, true), soon),
            CloseStep::Pump,
            "the window goes once"
        );
        assert_eq!(
            close_step(asked(false, false, false), soon),
            CloseStep::Pump,
            "CEF is not ready yet"
        );
        assert_eq!(close_step(asked(true, true, true), soon), CloseStep::Done);
        assert_eq!(
            close_step(asked(true, false, false), Duration::ZERO),
            CloseStep::Done,
            "a browser already gone needs nothing"
        );
    }

    #[test]
    fn the_close_destroys_the_window_anyway_when_cef_never_gets_ready_and_gives_up_at_the_timeout() {
        let just_before = FORCED_TEAR_DOWN_AFTER - Duration::from_millis(1);
        assert_eq!(close_step(asked(false, false, false), just_before), CloseStep::Pump);
        assert_eq!(
            close_step(asked(false, false, false), FORCED_TEAR_DOWN_AFTER),
            CloseStep::TearDown
        );
        assert_eq!(
            close_step(asked(false, false, true), CLOSE_TIMEOUT - Duration::from_millis(1)),
            CloseStep::Pump
        );
        assert_eq!(close_step(asked(false, false, true), CLOSE_TIMEOUT), CloseStep::GiveUp);
        assert_eq!(close_step(asked(false, true, false), CLOSE_TIMEOUT), CloseStep::GiveUp);
        assert_eq!(close_step(asked(true, false, true), CLOSE_TIMEOUT), CloseStep::Done);
    }

    #[test]
    fn the_inspect_item_uses_the_first_application_menu_id() {
        assert_eq!(INSPECT_COMMAND_ID, 26500);
    }

    #[test]
    fn the_pump_delay_follows_what_cef_asked_for_within_the_cap() {
        assert_eq!(next_pump_delay_ms(None), MAX_PUMP_DELAY_MS);
        assert_eq!(next_pump_delay_ms(Some(0)), 1);
        assert_eq!(next_pump_delay_ms(Some(-5)), 1);
        assert_eq!(next_pump_delay_ms(Some(10)), 10);
        assert_eq!(next_pump_delay_ms(Some(5_000)), MAX_PUMP_DELAY_MS);
        assert_eq!(next_pump_delay_ms(Some(i64::MAX)), MAX_PUMP_DELAY_MS);
    }

    #[test]
    fn scheduling_keeps_the_soonest_request_and_wakes_the_loop() {
        let woken = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let counter = Arc::clone(&woken);
        let wake = move || {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        };
        let pump = Pump::new(Arc::new(wake), true);

        pump.schedule(40);
        pump.schedule(15);
        pump.schedule(30);

        assert_eq!(woken.load(std::sync::atomic::Ordering::SeqCst), 3);
        assert_eq!(pump.peek(), Some(15));
        assert_eq!(pump.take(), Some(15));
        assert_eq!(pump.take(), None);
    }

    // The loop on macOS keeps every wake from before it runs: a start that takes seconds must not leave it one per request.
    #[test]
    fn requests_from_before_the_loop_runs_wake_nobody_and_are_not_lost() {
        let woken = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let counter = Arc::clone(&woken);
        let wake = move || {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        };
        let pump = Pump::new(Arc::new(wake), false);
        let guard = PumpGuard::default();

        for _ in 0..100 {
            pump.schedule(5);
        }
        assert_eq!(woken.load(std::sync::atomic::Ordering::SeqCst), 0);
        pump.start_waking();
        assert_eq!(woken.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(
            guard.run(&pump, || {}),
            5,
            "the pump call after the start gives the timer what CEF asked for"
        );

        pump.schedule(20);
        assert_eq!(woken.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    // A call from inside a pump call runs nothing; the running one asks for it again once it is over.
    #[test]
    fn the_pump_is_never_entered_again_while_it_runs() {
        let pump = Pump::new(Arc::new(|| {}), true);
        let guard = PumpGuard::default();
        let mut inner = None;

        guard.run(&pump, || {
            inner = Some(guard.run(&pump, || panic!("the pump was entered again")));
        });

        assert_eq!(inner, Some(1));
        assert_eq!(pump.peek(), Some(0), "the left out call is made as soon as possible");
        let mut ran = false;
        assert_eq!(guard.run(&pump, || ran = true), MAX_PUMP_DELAY_MS);
        assert!(ran, "the guard is open again");
    }

    #[test]
    fn the_wait_for_cefs_context_ends_with_the_context_or_the_limit() {
        let steps = std::cell::Cell::new(0);

        assert!(wait_until(
            || steps.get() == 3,
            || steps.set(steps.get() + 1),
            CONTEXT_TIMEOUT
        ));
        assert_eq!(steps.get(), 3);
        assert!(!wait_until(|| false, || {}, Duration::from_millis(5)));
    }

    // DevTools takes the script also without `Page.enable` and then never runs it: only both answers say that it will run.
    #[test]
    fn the_document_script_counts_as_registered_once_devtools_took_both_calls() {
        let answers = Answers::default();
        assert_eq!(answers.taken([4, 5]), None, "nothing answered yet");
        answers.note(5, true);
        assert_eq!(
            answers.taken([4, 5]),
            None,
            "the script was taken, the Page domain is not on"
        );
        answers.note(3, false);
        assert_eq!(answers.taken([4, 5]), None, "another call's answer says nothing");
        answers.note(4, true);
        assert_eq!(answers.taken([4, 5]), Some(true));
        // A refusal ends the wait at once, whichever call it is for.
        answers.note(6, false);
        assert_eq!(answers.taken([6, 7]), Some(false));
        assert_eq!(answers.taken([7, 6]), Some(false));
        assert_eq!(answers.taken([0, 7]), Some(false), "CEF refused the call itself");
        assert_eq!(answers.taken([4, 0]), Some(false));
    }

    #[test]
    fn the_document_script_is_the_page_volume_then_the_time_base() {
        assert_eq!(document_script(None, None), None);
        assert_eq!(document_script(None, Some("base();")), Some("base();".to_owned()));
        assert_eq!(document_script(Some(30), None), Some(pages::page_volume_shim(30)));
        let both = document_script(Some(30), Some("base();")).expect("a script");
        assert!(both.starts_with(&pages::page_volume_shim(30)), "the volume first");
        assert!(
            both.ends_with("\n;base();"),
            "then the time base, as a statement of its own"
        );
    }
}
