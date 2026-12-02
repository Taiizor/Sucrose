//! Windowed CEF browser hosted as a child of a renderer's desktop surface (D-013, D-32, D-036).
//!
//! [Findings 1 of the Phase 4 research] CEF runs on the thread that created the surface, with the external message
//! pump: CEF asks to be pumped through `OnScheduleMessagePumpWork` (see [`CefStart::wake`]), the renderer's loop calls
//! [`CefHost::do_work`] on that wake and on its pump timer, and there is no second message loop and no
//! multi-threaded message loop. Every method of [`CefHost`] must be called on that one thread.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

#[cfg(any(
    test,
    all(windows, any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64"))
))]
use std::sync::{Mutex, PoisonError};
pub use sucrose_engine_web::keys::{KeyAction, key_action};
use sucrose_engine_web::{
    args::{SucroseInputs, Switch},
    js::PageCall,
    profile::ProfileLease,
};

/// The longest the pump timer waits between two pump calls (about 30 Hz): CEF's own sample's safety net for work it
/// forgot to announce.
pub const MAX_PUMP_DELAY_MS: u32 = 33;

/// Why the CEF engine did not start. Every variant is a value for the renderer to report, never a panic (T-04-07).
#[derive(Debug, thiserror::Error)]
pub enum CefError {
    /// This build or this OS has no CEF engine (a Windows architecture without a pinned dist, other systems).
    #[error("CEF is not available on this system")]
    Unsupported,
    /// `libcef.dll` (or a file it needs) is missing or cannot be loaded.
    #[error("the CEF files are missing or cannot be loaded: {0}")]
    Load(String),
    /// CEF refused to initialise.
    #[error("CEF could not be initialised ({0})")]
    Initialize(String),
    /// CEF could not create the browser window.
    #[error("CEF could not create the browser window")]
    CreateBrowser,
    /// A Win32 call on the browser window failed.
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
    #[cfg(any(
        test,
        all(windows, any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64"))
    ))]
    pending: std::sync::atomic::AtomicI32,
    shown: std::sync::atomic::AtomicBool,
}

impl Default for Repainted {
    /// A page that was never hidden shows its picture.
    fn default() -> Self {
        Self {
            #[cfg(any(
                test,
                all(windows, any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64"))
            ))]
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
    #[cfg(any(
        test,
        all(windows, any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64"))
    ))]
    fn clear(&self) {
        self.pending.store(0, std::sync::atomic::Ordering::SeqCst);
        self.shown.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    /// The page was shown again and its frames were asked for under the DevTools message `id`; an id of 0 means CEF
    /// refused the call, and without an answer to wait for the page counts as shown.
    #[cfg(any(
        test,
        all(windows, any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64"))
    ))]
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
    #[cfg(any(
        test,
        all(windows, any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64"))
    ))]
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
    /// The executable CEF starts for its subprocesses: this one (D-036).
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
    /// What Sucrose's own switches are computed from: hardware acceleration, the debugging port of this renderer and the
    /// Windows build.
    pub sucrose: SucroseInputs,
    /// Whether developer mode is on (D-13): the context menu has Inspect, and F12 and Ctrl+Shift+I open DevTools. Off,
    /// the menu is empty and the DevTools shortcuts are swallowed. DevTools never open by themselves.
    pub developer_mode: bool,
    /// `General.UserAgent` as the service decided it (legacy `CefSettings.UserAgent`); empty keeps CEF's own.
    pub user_agent: String,
    /// A script that runs in every new document before the page's own scripts: the time base shim of a Web or Url page
    /// that is part of a theme group (D-04). `None` for a single wallpaper and for a generated page.
    pub document_start_script: Option<String>,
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

/// How long [`CefHost::close`] pumps for the browser to go away before it gives up and shuts CEF down anyway.
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

/// How long [`CefHost::close`] waits for CEF to be ready to close the browser (`DoClose`) before it destroys the
/// browser window anyway: a page whose unload handlers hang must not keep the window alive until CEF shuts down.
pub const FORCED_TEAR_DOWN_AFTER: Duration = Duration::from_secs(3);

/// What one turn of the close loop of [`CefHost::close`] does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseStep {
    /// `OnBeforeClose` came: the browser is gone and CEF can shut down.
    Done,
    /// Destroy the browser window, which completes the close: CEF is ready (`DoClose` came) or never got ready in
    /// time.
    TearDown,
    /// Pump CEF and look again.
    Pump,
    /// The time is up: CEF shuts down with the browser still open.
    GiveUp,
}

/// The next step of the close loop, given whether the browser is closed, whether CEF is ready to close it, whether its
/// window was already destroyed and how long the close has taken.
#[must_use]
pub fn close_step(closed: bool, ready: bool, torn_down: bool, elapsed: Duration) -> CloseStep {
    if closed {
        CloseStep::Done
    } else if elapsed >= CLOSE_TIMEOUT {
        CloseStep::GiveUp
    } else if !torn_down && (ready || elapsed >= FORCED_TEAR_DOWN_AFTER) {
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

/// The command id of the context menu's Inspect item: the first id CEF leaves to applications (`MENU_ID_USER_FIRST`).
pub const INSPECT_COMMAND_ID: i32 = 26500;

/// The pump requests CEF made, kept until the surface thread serves them.
#[cfg(any(
    test,
    all(windows, any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64"))
))]
struct Pump {
    requested: Mutex<Option<i64>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

#[cfg(any(
    test,
    all(windows, any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64"))
))]
impl Pump {
    /// CEF wants a pump call in `delay_ms` (any thread): remember the soonest and wake the surface thread.
    fn schedule(&self, delay_ms: i64) {
        {
            let mut requested = self.requested.lock().unwrap_or_else(PoisonError::into_inner);
            *requested = Some(requested.map_or(delay_ms, |old| old.min(delay_ms)));
        }
        (self.wake)();
    }

    fn take(&self) -> Option<i64> {
        self.requested.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    fn peek(&self) -> Option<i64> {
        *self.requested.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(all(windows, any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64")))]
mod imp {
    use std::{
        cell::{Cell, RefCell},
        path::Path,
        sync::{
            Arc, Mutex, PoisonError,
            atomic::{AtomicBool, Ordering},
        },
        thread::{self, ThreadId},
        time::{Duration, Instant},
    };

    use cef::{args::Args, *};
    use windows::Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        System::LibraryLoader::LoadLibraryW,
        UI::WindowsAndMessaging::{
            DestroyWindow, FindWindowExW, GWL_STYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect, PostMessageW,
            SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
            SetWindowLongPtrW, SetWindowPos, ShowWindow, WS_EX_NOACTIVATE, WS_THICKFRAME, WS_VISIBLE,
        },
    };
    use windows::core::{PCWSTR, w};

    use sucrose_engine_web::{
        args::{Switch, plan_cef_command_line},
        youtube::{https_host, referer_for},
    };

    use super::{
        CefError, CefStart, CloseStep, FocusRequest, Freeze, IGNORE_CERTIFICATE_ERRORS_SWITCH, INSPECT_COMMAND_ID,
        KeyAction, LoadedCallback, PageCallsCallback, ProfileLease, Pump, Repainted, THROTTLE_RATE, TWO_FRAMES,
        USER_DATA_DIR_SWITCH, browser_size, close_step, do_close_answer, key_action, next_pump_delay_ms,
        set_focus_answer, settings_values,
    };

    /// `EVENTFLAG_SHIFT_DOWN` and `EVENTFLAG_CONTROL_DOWN` of a CEF key event's modifiers.
    const SHIFT_DOWN: u32 = 1 << 1;
    const CONTROL_DOWN: u32 = 1 << 2;

    /// The window info of the wallpaper browser: a child of the desktop surface at 0,0, `width` x `height`, created
    /// hidden and shown by [`show_browser_window`] once CEF has made it, and with `WS_EX_NOACTIVATE`.
    ///
    /// Without `WS_EX_NOACTIVATE` in the window info CEF shows Chromium's widget with `SW_SHOWNORMAL`, and Chromium then
    /// activates it (`SetForegroundWindow`) and gives it the focus (`SetFocus`) while the browser is made. The surface
    /// shares the shell's input state, so that takes the keyboard focus of the desktop and activates Progman, which can
    /// take the foreground from the user's window (debug session cef-start-steals-focus). CEF copies the style onto the
    /// widget for that first show only, so a forwarded click still focuses the page; the browser window keeps it, which
    /// changes nothing else for a child window. The legacy host (CefSharp's `ActivateBrowserOnCreation` off) did the same.
    ///
    /// Chromium's widget window inside the browser window (`Chrome_WidgetWin_1`) has `WS_THICKFRAME` and keeps the
    /// default sizing frame from its first `WM_NCCALCSIZE` until its first frame change. In a visible browser window
    /// Windows paints that classic 7 px frame into the desktop surface during the creation, and nothing paints over it:
    /// the widget never paints its client area with GDI, so the frame stays on screen until the GPU process shows the
    /// first frame of the page, a light border around the screen while a wallpaper loads (debug session
    /// web-loading-white-border). A hidden window paints nothing while it is made.
    fn wallpaper_window_info(parent: cef::sys::HWND, width: i32, height: i32) -> WindowInfo {
        let mut info = WindowInfo {
            runtime_style: RuntimeStyle::ALLOY,
            ..WindowInfo::default()
        }
        .set_as_child(
            parent,
            &Rect {
                x: 0,
                y: 0,
                width,
                height,
            },
        );
        info.style &= !WS_VISIBLE.0;
        info.ex_style |= WS_EX_NOACTIVATE.0;
        info
    }

    /// Shows the browser window that [`wallpaper_window_info`] created hidden, after taking the sizing frame off
    /// Chromium's widget ([`drop_sizing_frame`]). A widget that still has a non-client frame is logged, because that
    /// frame would show until the page's first frame.
    fn show_browser_window(browser: &Browser) {
        let Some(host) = browser.host() else {
            tracing::warn!("the browser has no host, its window cannot be shown");
            return;
        };
        let window = HWND(host.window_handle().0.cast());
        let widget = chromium_widget(window);
        if let Some(widget) = widget {
            drop_sizing_frame(widget);
        }
        let frame = widget.and_then(non_client_size);
        // SAFETY: `window` belongs to this thread's browser; ShowWindow validates the handle. The return value is the
        // previous visibility, which is not needed.
        let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
        match frame {
            Some((0, 0)) | None => tracing::debug!(widget = widget.is_some(), "browser window shown"),
            Some((width, height)) => tracing::warn!(
                width,
                height,
                "the Chromium widget still has a window frame when its browser window is shown; it may show as a border \
                 until the page's first frame"
            ),
        }
    }

    /// Chromium's widget window inside the browser window `window` (`Chrome_WidgetWin_1`). Only this browser's own window
    /// is searched.
    fn chromium_widget(window: HWND) -> Option<HWND> {
        // SAFETY: `window` is this thread's browser window and the class is a valid NUL-terminated literal;
        // FindWindowExW only reads the window tree and fails for a window that is gone.
        unsafe { FindWindowExW(Some(window), None, w!("Chrome_WidgetWin_1"), PCWSTR::null()) }.ok()
    }

    /// Hides or shows the browser window `window` together with Chromium's widget window `widget` inside it, without
    /// activating either. The browser window alone is not enough after a lifecycle freeze: `Page.setWebLifecycleState`
    /// `frozen` hides the page, `active` does not show it again, and Chromium shows it again only when its widget window
    /// itself is shown; with the browser window alone the page stayed hidden and black after a Heavy resume (debug
    /// session cef-heavy-resume-stays-black). The order is [`show_order`].
    fn set_shown(window: HWND, widget: Option<HWND>, shown: bool) {
        let command = if shown { SW_SHOWNOACTIVATE } else { SW_HIDE };
        let order = show_order(shown).map(|part| match part {
            Part::Window => Some(window),
            Part::Widget => widget,
        });
        for hwnd in order.into_iter().flatten() {
            // SAFETY: a window of this thread's browser; ShowWindow validates the handle. The return value is the
            // previous visibility, which is not needed.
            let _ = unsafe { ShowWindow(hwnd, command) };
        }
    }

    /// One of the two windows [`set_shown`] hides or shows.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Part {
        /// The browser window CEF made as a child of the surface.
        Window,
        /// Chromium's widget window inside it.
        Widget,
    }

    /// The order in which [`set_shown`] changes the two windows. A widget shown inside a browser window that is still
    /// hidden does not count for Chromium: the thaw that showed the widget first left the page hidden and black in 3 of 3
    /// runs. So the widget is shown once the browser window is visible again, and hidden while the browser window still
    /// shows it.
    fn show_order(shown: bool) -> [Part; 2] {
        if shown {
            [Part::Window, Part::Widget]
        } else {
            [Part::Widget, Part::Window]
        }
    }

    /// Takes `WS_THICKFRAME` off Chromium's widget window. Its `WM_NCCALCSIZE` gives the whole window to the page, but
    /// `DefWindowProc` still draws the classic sizing frame of a `WS_THICKFRAME` window over the client area on some
    /// non-client messages (the frame came back about 0.4 s after the show, with the widget's title and size unchanged,
    /// and stayed until the page's first GPU frame). A child of the desktop surface is never resized with the mouse, so
    /// the style has no use here.
    fn drop_sizing_frame(widget: HWND) {
        // SAFETY: reads a style of a window of this thread's browser; 0 for a window that is gone.
        let style = unsafe { GetWindowLongPtrW(widget, GWL_STYLE) } as u32;
        let Some(without) = without_sizing_frame(style) else {
            return;
        };
        // SetWindowLongPtrW takes isize on 64-bit Windows and is SetWindowLongW with i32 on 32-bit Windows, so the cast
        // follows the pointer width; GWL_STYLE keeps the same 32 bits either way.
        // SAFETY: changes a style of a window of this thread's browser; the return value is the old style.
        let _ = unsafe { SetWindowLongPtrW(widget, GWL_STYLE, without as _) };
        // SAFETY: plain handle and flags; only the frame is recalculated (no move, size, z-order or activation).
        let changed = unsafe {
            SetWindowPos(
                widget,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        if let Err(error) = changed {
            tracing::warn!(%error, "the Chromium widget's frame change was not applied");
        }
    }

    /// `style` without `WS_THICKFRAME`, or `None` when it has none.
    fn without_sizing_frame(style: u32) -> Option<u32> {
        let frame = WS_THICKFRAME.0;
        (style & frame != 0).then_some(style & !frame)
    }

    /// How much wider and taller `window` is than its client area: the size of its non-client frame.
    fn non_client_size(window: HWND) -> Option<(i32, i32)> {
        let mut outer = RECT::default();
        let mut client = RECT::default();
        // SAFETY: both rectangles are valid out pointers; the calls fail for a window that is gone.
        unsafe { GetWindowRect(window, &mut outer) }.ok()?;
        // SAFETY: as above.
        unsafe { GetClientRect(window, &mut client) }.ok()?;
        Some((
            (outer.right - outer.left) - (client.right - client.left),
            (outer.bottom - outer.top) - (client.bottom - client.top),
        ))
    }

    /// What the handlers share with the host.
    struct Shared {
        /// `OnBeforeClose` came for the wallpaper browser.
        closed: AtomicBool,
        /// `close` has started: a `DoClose` now answers Sucrose's own `CloseBrowser`.
        closing: AtomicBool,
        /// `DoClose` came while closing: CEF waits for Sucrose to destroy the browser window.
        ready_to_close: AtomicBool,
        on_loaded: LoadedCallback,
        page_calls: PageCallsCallback,
        /// The browser was made on about:blank so that the document-start script could be registered before the page
        /// loads: the load end of that blank page is not the wallpaper's first frame.
        skip_blank: AtomicBool,
        /// The shim to run when the page has loaded, set only when DevTools did not take it at document start.
        late_script: Mutex<Option<String>>,
    }

    wrap_browser_process_handler! {
        struct PumpHandler {
            pump: Arc<Pump>,
        }

        impl BrowserProcessHandler {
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
                    tracing::debug!("the blank page the time base script was registered on finished loading");
                    return;
                }
                tracing::info!(url = ?url, status = http_status_code, "page loaded");
                // The fallback of a time base shim DevTools did not take at document start: it runs now, late.
                let late = self.shared.late_script.lock().unwrap_or_else(PoisonError::into_inner).take();
                if let Some(script) = late {
                    frame.execute_java_script(
                        Some(&CefString::from(script.as_str())),
                        Some(&CefString::from("sucrose://page-call")),
                        0,
                    );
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

    /// Destroys the browser's own window, a child of the desktop surface. With `DoClose` answered 1 this is what
    /// completes the close: CEF sees the window go, destroys the browser and calls `OnBeforeClose`.
    fn tear_down(browser: &Browser) {
        let Some(host) = browser.host() else { return };
        let window = HWND(host.window_handle().0.cast());
        // SAFETY: the window is this browser's own window, which CEF created on this thread (the thread that runs CEF
        // with the external message pump), so DestroyWindow may destroy it here; it validates the handle and fails for
        // a window that is gone, which only means the close already happened.
        if let Err(error) = unsafe { DestroyWindow(window) } {
            tracing::debug!(%error, "the browser window is already gone");
        }
    }

    /// The address a browser is made on while a document-start script is registered before the wallpaper page loads.
    const BLANK_PAGE: &str = "about:blank";

    /// Registers `script` with the DevTools protocol (`Page.addScriptToEvaluateOnNewDocument`) through the browser host
    /// in this process: it runs in every new document of the browser before the page's own scripts. Nothing opens a
    /// port or a channel; the page gets no way back. `false` when CEF refused the call.
    fn register_document_script(browser: &Browser, script: &str) -> bool {
        let Some(host) = browser.host() else { return false };
        let Some(mut params) = dictionary_value_create() else {
            return false;
        };
        if params.set_string(Some(&CefString::from("source")), Some(&CefString::from(script))) != 1 {
            return false;
        }
        host.execute_dev_tools_method(
            0,
            Some(&CefString::from("Page.addScriptToEvaluateOnNewDocument")),
            Some(&mut params),
        ) != 0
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
    /// the page point `inspect_at` when given. Only ever called for a user action (D-13).
    fn show_devtools(browser: &Browser, inspect_at: Option<&Point>) {
        let Some(host) = browser.host() else { return };
        let window_info = WindowInfo {
            runtime_style: RuntimeStyle::ALLOY,
            ..WindowInfo::default()
        }
        .set_as_popup(cef::sys::HWND(std::ptr::null_mut()), "Sucrose DevTools");
        host.show_dev_tools(Some(&window_info), None, None, inspect_at);
    }

    wrap_context_menu_handler! {
        struct PageMenu {
            developer_mode: bool,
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
                    show_devtools(browser, at.as_ref());
                }
                1
            }
        }
    }

    wrap_keyboard_handler! {
        struct PageKeys {
            developer_mode: bool,
        }

        impl KeyboardHandler {
            // F12 and Ctrl+Shift+I open DevTools in developer mode; with it off the legacy blocked keys and the DevTools
            // shortcuts are swallowed (D-13). See `key_action`.
            fn on_pre_key_event(
                &self,
                browser: Option<&mut Browser>,
                event: Option<&KeyEvent>,
                _os_event: Option<&mut cef::sys::MSG>,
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
                            show_devtools(browser, None);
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

    wrap_client! {
        struct HostClient {
            life_span: LifeSpanHandler,
            load: LoadHandler,
            download: DownloadHandler,
            menu: ContextMenuHandler,
            keys: KeyboardHandler,
            focus: FocusHandler,
            requests: RequestHandler,
        }

        impl Client {
            fn life_span_handler(&self) -> Option<LifeSpanHandler> {
                Some(self.life_span.clone())
            }

            fn load_handler(&self) -> Option<LoadHandler> {
                Some(self.load.clone())
            }

            fn download_handler(&self) -> Option<DownloadHandler> {
                Some(self.download.clone())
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
        }
    }

    /// A CEF browser embedded in a window of this thread. Create it, pump it and close it on one thread.
    pub struct CefHost {
        browser: Browser,
        pump: Arc<Pump>,
        shared: Arc<Shared>,
        thread: ThreadId,
        /// Held until CEF has shut down: the profile folder is this instance's for as long as CEF may touch it.
        profile: Option<Arc<ProfileLease>>,
        /// The Chromium widget window that gets the forwarded input messages (0 until found).
        target: Cell<isize>,
        /// What the Heavy step did, until [`CefHost::thaw`] undoes it.
        frozen: Cell<Option<Freeze>>,
        /// Whether the page shows a picture again after the latest Heavy resume.
        repainted: Arc<Repainted>,
        /// The DevTools observer that marks [`CefHost::repainted`], registered at the first Heavy step; `Some(None)`
        /// when CEF refused it.
        observer: RefCell<Option<Option<Registration>>>,
        /// Whether the missing widget was already reported.
        target_missing_logged: Cell<bool>,
    }

    impl std::fmt::Debug for CefHost {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("CefHost").finish_non_exhaustive()
        }
    }

    /// Loads `libcef.dll` from beside this executable, so that a missing or broken file is an error value:
    /// the delay-load helper would raise an exception in the first CEF call instead. The handle stays loaded, and the
    /// delay-load finds the module by name.
    fn probe_library() -> Result<(), CefError> {
        let dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .ok_or_else(|| CefError::Load("the folder of this program is unknown".to_owned()))?;
        let library = dir.join("libcef.dll");
        if !library.is_file() {
            return Err(CefError::Load("libcef.dll is not next to this program".to_owned()));
        }
        // SAFETY: loading a DLL by full path from the program's own folder; the pinned CEF dist (hash-verified by
        // xtask) is what is there, and the module is never unloaded.
        unsafe { LoadLibraryW(&windows::core::HSTRING::from(library.as_os_str())) }
            .map(|_| ())
            .map_err(|error| CefError::Load(error.to_string()))
    }

    fn utf8(path: &Path, what: &str) -> Result<String, CefError> {
        path.to_str()
            .map(str::to_owned)
            .ok_or_else(|| CefError::Initialize(format!("the {what} path is not valid UTF-8")))
    }

    impl CefHost {
        /// Initialises CEF on this thread and opens a windowed browser as a child of the window `parent_hwnd`,
        /// covering `rect` (left, top, right, bottom; the child sits at 0,0 of its parent), showing `url`.
        pub fn start(parent_hwnd: u64, rect: [i32; 4], url: &str, start: &CefStart) -> Result<Self, CefError> {
            probe_library()?;
            // CEF requires the API version before any other call.
            let _ = cef::api_hash(cef::sys::CEF_API_VERSION_LAST, 0);
            let pump = Arc::new(Pump {
                requested: Mutex::new(None),
                wake: Arc::clone(&start.wake),
            });
            let shared = Arc::new(Shared {
                closed: AtomicBool::new(false),
                closing: AtomicBool::new(false),
                ready_to_close: AtomicBool::new(false),
                on_loaded: Arc::clone(&start.on_loaded),
                page_calls: Arc::clone(&start.page_calls),
                skip_blank: AtomicBool::new(false),
                late_script: Mutex::new(None),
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
                PumpHandler::new(Arc::clone(&pump)),
                values.ignore_certificate_errors,
                plan.applied,
                values.user_data_dir.clone(),
            );
            let settings = Settings {
                no_sandbox: 1,
                external_message_pump: 1,
                multi_threaded_message_loop: 0,
                windowless_rendering_enabled: 0,
                browser_subprocess_path: CefString::from(utf8(&start.subprocess_path, "subprocess")?.as_str()),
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
            let args = Args::new();
            // SAFETY-free API, but it is the call that starts Chromium: it must run on the thread that pumps.
            let initialised = cef::initialize(
                Some(args.as_main_args()),
                Some(&settings),
                Some(&mut app),
                std::ptr::null_mut(),
            );
            if initialised != 1 {
                return Err(CefError::Initialize(format!("initialize returned {initialised}")));
            }
            // The virtual origin must exist before the first navigation, or the page request goes to the network.
            if !crate::scheme::register(start.roots.clone()) {
                cef::shutdown();
                return Err(CefError::Initialize(
                    "the scheme handler of the virtual origin could not be registered".to_owned(),
                ));
            }
            let (width, height) = browser_size(rect);
            // SAFETY-free: the handle is only an identifier CEF passes to Win32.
            let parent = cef::sys::HWND(parent_hwnd as usize as *mut cef::sys::HWND__);
            let window_info = wallpaper_window_info(parent, width, height);
            let browser_settings = BrowserSettings {
                // Opaque black until the page paints.
                background_color: 0xFF00_0000,
                ..BrowserSettings::default()
            };
            let mut client = HostClient::new(
                SpanHandler::new(Arc::clone(&shared)),
                PageLoadHandler::new(Arc::clone(&shared)),
                NoDownloads::new(),
                PageMenu::new(start.developer_mode),
                PageKeys::new(start.developer_mode),
                PageFocus::new(),
                PageRequests::new(RefererFill::new()),
            );
            // A time base shim must be in place before the page's own scripts run: the browser is made on about:blank, the
            // script is registered with DevTools, and then the page is loaded.
            let first = if start.document_start_script.is_some() {
                BLANK_PAGE
            } else {
                url
            };
            if start.document_start_script.is_some() {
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
            if let Some(script) = &start.document_start_script {
                if register_document_script(&browser, script) {
                    tracing::info!("time base script registered at document start");
                } else {
                    // Best effort: the shim runs when the page has loaded instead, which offsets the clocks from then on.
                    tracing::warn!("DevTools did not take the time base script; it runs after the page loaded instead");
                    *shared.late_script.lock().unwrap_or_else(PoisonError::into_inner) = Some(script.clone());
                }
                if let Some(frame) = browser.main_frame() {
                    frame.load_url(Some(&CefString::from(url)));
                }
            }
            show_browser_window(&browser);
            Ok(Self {
                browser,
                pump,
                shared,
                thread: thread::current().id(),
                profile: start.profile.clone(),
                target: Cell::new(0),
                frozen: Cell::new(None),
                repainted: Arc::new(Repainted::default()),
                observer: RefCell::new(None),
                target_missing_logged: Cell::new(false),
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
            let taken = self.pump.take();
            cef::do_message_loop_work();
            // Work CEF asked for while it ran counts; a request that was due now was just served.
            next_pump_delay_ms(self.pump.peek().or(taken.filter(|delay| *delay > 0)))
        }

        /// Moves the browser window onto the surface rectangle (left, top, right, bottom; physical pixels), to 0,0
        /// of its parent and the size of the rectangle.
        pub fn set_rect(&self, rect: [i32; 4]) -> Result<(), CefError> {
            let host = self
                .browser
                .host()
                .ok_or_else(|| CefError::Window("the browser has no host".to_owned()))?;
            let handle = host.window_handle();
            let (width, height) = browser_size(rect);
            // SAFETY: the window belongs to this thread's browser; SetWindowPos validates the handle and fails with
            // an error for a window that is gone.
            unsafe {
                SetWindowPos(
                    HWND(handle.0.cast()),
                    None,
                    0,
                    0,
                    width,
                    height,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            }
            .map_err(|error| CefError::Window(error.to_string()))
        }

        /// The Chromium widget of this browser: the child `Chrome_WidgetWin_0` of the browser window, else
        /// `Chrome_WidgetWin_1`, as the legacy app finds it. Only this browser's own window is searched (T-04-46).
        fn input_target(&self) -> Option<isize> {
            let cached = self.target.get();
            if cached != 0 {
                return Some(cached);
            }
            let host = self.browser.host()?;
            let browser = HWND(host.window_handle().0.cast());
            for (name, class) in [
                ("Chrome_WidgetWin_0", w!("Chrome_WidgetWin_0")),
                ("Chrome_WidgetWin_1", w!("Chrome_WidgetWin_1")),
            ] {
                // SAFETY: `browser` is the window of this thread's browser and the class is a valid NUL-terminated
                // literal; FindWindowExW only reads the window tree and fails for a window that is gone.
                if let Ok(child) = unsafe { FindWindowExW(Some(browser), None, class, PCWSTR::null()) } {
                    tracing::debug!(class = name, "input target found");
                    self.target.set(child.0 as isize);
                    return Some(child.0 as isize);
                }
            }
            if !self.target_missing_logged.replace(true) {
                tracing::warn!("the browser has no Chromium widget window yet, input is not forwarded until it has");
            }
            None
        }

        /// Posts one legacy input message to the Chromium widget of this browser; `false` when there is no such window
        /// (yet) or the post failed.
        pub fn post_to_widget(&self, message: u32, wparam: usize, lparam: isize) -> bool {
            let Some(target) = self.input_target() else {
                return false;
            };
            // SAFETY: plain integers and a window handle of this browser; PostMessageW validates the handle and fails
            // for a window that is gone, which is handled below.
            let posted = unsafe {
                PostMessageW(
                    Some(HWND(target as *mut core::ffi::c_void)),
                    message,
                    WPARAM(wparam),
                    LPARAM(lparam),
                )
            };
            if posted.is_err() {
                // The widget may have been recreated: look for it again next time.
                self.target.set(0);
            }
            posted.is_ok()
        }

        /// Turns the mouse wheel by `delta` (120 per notch) at `(x, y)` of the page, through the browser host.
        pub fn send_mouse_wheel(&self, x: i32, y: i32, delta: i32) {
            if let Some(host) = self.browser.host() {
                host.send_mouse_wheel_event(Some(&MouseEvent { x, y, modifiers: 0 }), 0, delta);
            }
        }

        /// Shows DevTools for this browser in a window of its own: the Portal's Open DevTools button (D-13).
        pub fn open_devtools(&self) {
            show_devtools(&self.browser, None);
        }

        /// Mutes or unmutes the audio of this browser (`CefBrowserHost::SetAudioMuted`): a mute that belongs to the page
        /// and ends with it, never to a session of the executable (D-045).
        pub fn set_audio_muted(&self, muted: bool) {
            if let Some(host) = self.browser.host() {
                host.set_audio_muted(i32::from(muted));
            }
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

        /// The Heavy step of a pause (D-044): hides the browser window with Chromium's widget in it ([`set_shown`]) and
        /// freezes the page lifecycle over the in-process DevTools protocol (`Page.setWebLifecycleState`); when CEF
        /// refuses that, the page's CPU is throttled instead (`Emulation.setCPUThrottlingRate`). The surface holds the
        /// picture meanwhile. A page that is frozen already stays as it is.
        pub fn freeze(&self) -> Freeze {
            if let Some(done) = self.frozen.get() {
                return done;
            }
            self.observe_frames();
            self.repainted.clear();
            if let Some(host) = self.browser.host() {
                let window = HWND(host.window_handle().0.cast());
                set_shown(window, chromium_widget(window), false);
            }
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

        /// Undoes [`CefHost::freeze`]: the lifecycle is active again (or the throttle off), then the browser window and
        /// Chromium's widget are shown without activating them, which makes the page visible again. Nothing happens for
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
            if let Some(host) = self.browser.host() {
                let window = HWND(host.window_handle().0.cast());
                let widget = chromium_widget(window);
                if widget.is_none() {
                    tracing::warn!(
                        "the browser window has no Chromium widget; the page may stay hidden after the resume"
                    );
                }
                set_shown(window, widget, true);
            }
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

        /// Closes the browser, pumps until it is gone and shuts CEF down. Call it before the surface is dropped.
        ///
        /// CEF never gets to send its own close message (see `do_close_answer`): once it is ready (`DoClose`), or
        /// after [`super::FORCED_TEAR_DOWN_AFTER`] without that, the browser window is destroyed here, and CEF ends
        /// the browser with `OnBeforeClose`.
        pub fn close(self) {
            let Self {
                browser,
                shared,
                profile,
                observer,
                ..
            } = self;
            // A CEF reference: it goes before the browser closes.
            drop(observer);
            // Before CloseBrowser: CEF may ask DoClose from inside it.
            shared.closing.store(true, Ordering::SeqCst);
            if let Some(host) = browser.host() {
                host.close_browser(1);
            }
            let started = Instant::now();
            let mut torn_down = false;
            loop {
                let ready = shared.ready_to_close.load(Ordering::SeqCst);
                match close_step(
                    shared.closed.load(Ordering::SeqCst),
                    ready,
                    torn_down,
                    started.elapsed(),
                ) {
                    CloseStep::Done => {
                        tracing::info!(elapsed_ms = started.elapsed().as_millis(), "the CEF browser closed");
                        break;
                    }
                    CloseStep::GiveUp => {
                        tracing::warn!("the CEF browser did not close in time, CEF shuts down anyway");
                        break;
                    }
                    CloseStep::TearDown => {
                        if !ready {
                            tracing::warn!("CEF was not ready to close the browser in time, its window is destroyed");
                        }
                        tear_down(&browser);
                        torn_down = true;
                    }
                    CloseStep::Pump => {
                        cef::do_message_loop_work();
                        thread::sleep(Duration::from_millis(10));
                    }
                }
            }
            // Every CEF reference goes before shutdown.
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
                on_loaded: Arc::new(|_, _| {}),
                page_calls: Arc::new(|_, _| Vec::new()),
                skip_blank: AtomicBool::new(false),
                late_script: Mutex::new(None),
            })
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

        // Only builds the window info; no CEF code runs.
        #[test]
        fn the_wallpaper_browser_window_is_made_hidden_and_not_activating_as_a_child_of_the_surface() {
            let parent = cef::sys::HWND(0x1234 as *mut cef::sys::HWND__);
            let info = wallpaper_window_info(parent, 1920, 1080);

            assert_eq!(
                info.style & WS_VISIBLE.0,
                0,
                "a visible browser window lets Windows paint the Chromium widget's sizing frame into the surface"
            );
            let child = windows::Win32::UI::WindowsAndMessaging::WS_CHILD.0;
            assert_eq!(info.style & child, child, "it stays a child window of the surface");
            assert_eq!(
                info.ex_style & WS_EX_NOACTIVATE.0,
                WS_EX_NOACTIVATE.0,
                "without it CEF shows the widget activating and focused, which takes the desktop's focus and can take \
                 the foreground from the user's window"
            );
            assert_eq!(info.parent_window.0, parent.0);
            assert_eq!(
                (info.bounds.x, info.bounds.y, info.bounds.width, info.bounds.height),
                (0, 0, 1920, 1080)
            );
            assert_eq!(info.runtime_style, RuntimeStyle::ALLOY);
        }

        #[test]
        fn only_the_sizing_frame_is_taken_off_a_window_style() {
            // Chromium's widget style seen under the surface: WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS |
            // WS_CLIPCHILDREN | WS_THICKFRAME | WS_MAXIMIZEBOX.
            assert_eq!(without_sizing_frame(0x5605_0000), Some(0x5601_0000));
            assert_eq!(
                without_sizing_frame(0x5601_0000),
                None,
                "a style without the frame stays as it is"
            );
        }

        // A plain Win32 window stands in for Chromium's widget: a hidden child with WS_THICKFRAME gets the default
        // sizing frame, and after drop_sizing_frame it has no style bit and no non-client area left to paint.
        #[test]
        fn a_widget_without_its_sizing_frame_has_no_frame_left_to_paint() {
            use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, WINDOW_EX_STYLE, WS_CHILD, WS_POPUP};

            // SAFETY: the system STATIC class with valid literals, no menu or creation data; the windows are never
            // shown and are destroyed below.
            let parent = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!("sucrose test parent"),
                    WS_POPUP,
                    0,
                    0,
                    400,
                    300,
                    None,
                    None,
                    None,
                    None,
                )
            }
            .expect("a hidden STATIC window can be created");
            // SAFETY: as above, a child of the window made just above.
            let widget = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!("sucrose test widget"),
                    WS_CHILD | WS_VISIBLE | WS_THICKFRAME,
                    0,
                    0,
                    400,
                    300,
                    Some(parent),
                    None,
                    None,
                    None,
                )
            }
            .expect("a child STATIC window can be created");
            let before = non_client_size(widget).expect("the test window has a size");

            drop_sizing_frame(widget);

            let after = non_client_size(widget).expect("the test window has a size");
            // SAFETY: reads a style of the test window.
            let style = unsafe { GetWindowLongPtrW(widget, GWL_STYLE) } as u32;
            // SAFETY: destroys the test windows this thread made; the child goes with its parent.
            unsafe { DestroyWindow(parent) }.expect("the test window can be destroyed");
            assert!(
                before.0 > 0 && before.1 > 0,
                "a WS_THICKFRAME child starts with a sizing frame: {before:?}"
            );
            assert_eq!(after, (0, 0), "no non-client frame is left");
            assert_eq!(style & WS_THICKFRAME.0, 0);
            assert_ne!(style & WS_VISIBLE.0, 0, "nothing else of the style changes");
        }

        // Plain STATIC windows stand in for the browser window and Chromium's widget; the parent is never shown, so
        // nothing appears on the desktop, and the style bit says what ShowWindow did.
        #[test]
        fn the_heavy_step_hides_and_shows_chromiums_widget_with_the_browser_window() {
            use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, WINDOW_EX_STYLE, WS_CHILD, WS_POPUP};

            // SAFETY: the system STATIC class with valid literals, no menu or creation data; the top window is never
            // shown and is destroyed below.
            let top = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!("sucrose test surface"),
                    WS_POPUP,
                    0,
                    0,
                    400,
                    300,
                    None,
                    None,
                    None,
                    None,
                )
            }
            .expect("a hidden STATIC window can be created");
            let child = |parent: HWND, name: PCWSTR| {
                // SAFETY: as above, a visible child of a window this thread made.
                unsafe {
                    CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        w!("STATIC"),
                        name,
                        WS_CHILD | WS_VISIBLE,
                        0,
                        0,
                        400,
                        300,
                        Some(parent),
                        None,
                        None,
                        None,
                    )
                }
                .expect("a child STATIC window can be created")
            };
            let window = child(top, w!("sucrose test browser window"));
            let widget = child(window, w!("sucrose test widget"));
            // SAFETY: reads a style of a test window.
            let visible = |hwnd: HWND| unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32 & WS_VISIBLE.0 != 0;

            set_shown(window, Some(widget), false);
            let hidden = (visible(window), visible(widget));
            set_shown(window, Some(widget), true);
            let shown = (visible(window), visible(widget));
            set_shown(window, None, false);
            let without_widget = (visible(window), visible(widget));
            // SAFETY: destroys the test windows this thread made; the children go with their parent.
            unsafe { DestroyWindow(top) }.expect("the test window can be destroyed");

            assert_eq!(
                hidden,
                (false, false),
                "the freeze hides Chromium's widget, not only the browser window"
            );
            assert_eq!(shown, (true, true), "the thaw shows both again");
            assert_eq!(
                without_widget,
                (false, true),
                "a browser window without a widget is still hidden"
            );
        }

        #[test]
        fn chromiums_widget_changes_only_inside_a_visible_browser_window() {
            assert_eq!(
                show_order(false),
                [Part::Widget, Part::Window],
                "the widget is hidden while the browser window still shows it"
            );
            assert_eq!(
                show_order(true),
                [Part::Window, Part::Widget],
                "the widget is shown once the browser window is visible again"
            );
        }
    }
}

/// Targets without a CEF build (other systems and other Windows architectures): starting reports [`CefError::Unsupported`].
#[cfg(not(all(windows, any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64"))))]
mod imp {
    use super::{CefError, CefStart, Freeze, MAX_PUMP_DELAY_MS, Repainted};

    /// Placeholder: no CEF on this target.
    #[derive(Debug)]
    pub struct CefHost;

    impl CefHost {
        /// Always fails: there is no CEF on this target.
        pub fn start(_parent_hwnd: u64, _rect: [i32; 4], _url: &str, _start: &CefStart) -> Result<Self, CefError> {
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
        pub fn send_mouse_wheel(&self, _x: i32, _y: i32, _delta: i32) {}

        /// Does nothing: there is no browser window.
        pub fn post_to_widget(&self, _message: u32, _wparam: usize, _lparam: isize) -> bool {
            false
        }

        /// Does nothing.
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

    #[test]
    fn the_close_destroys_the_browser_window_once_cef_is_ready() {
        let soon = Duration::from_millis(20);
        assert_eq!(close_step(false, true, false, soon), CloseStep::TearDown);
        assert_eq!(
            close_step(false, true, true, soon),
            CloseStep::Pump,
            "the window goes once"
        );
        assert_eq!(
            close_step(false, false, false, soon),
            CloseStep::Pump,
            "CEF is not ready yet"
        );
        assert_eq!(close_step(true, true, true, soon), CloseStep::Done);
        assert_eq!(
            close_step(true, false, false, Duration::ZERO),
            CloseStep::Done,
            "a browser already gone needs nothing"
        );
    }

    #[test]
    fn the_close_destroys_the_window_anyway_when_cef_never_gets_ready_and_gives_up_at_the_timeout() {
        let just_before = FORCED_TEAR_DOWN_AFTER - Duration::from_millis(1);
        assert_eq!(close_step(false, false, false, just_before), CloseStep::Pump);
        assert_eq!(
            close_step(false, false, false, FORCED_TEAR_DOWN_AFTER),
            CloseStep::TearDown
        );
        assert_eq!(
            close_step(false, false, true, CLOSE_TIMEOUT - Duration::from_millis(1)),
            CloseStep::Pump
        );
        assert_eq!(close_step(false, false, true, CLOSE_TIMEOUT), CloseStep::GiveUp);
        assert_eq!(close_step(false, true, false, CLOSE_TIMEOUT), CloseStep::GiveUp);
        assert_eq!(close_step(true, false, true, CLOSE_TIMEOUT), CloseStep::Done);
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
        let pump = Pump {
            requested: Mutex::new(None),
            wake: Arc::new(move || {
                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }),
        };

        pump.schedule(40);
        pump.schedule(15);
        pump.schedule(30);

        assert_eq!(woken.load(std::sync::atomic::Ordering::SeqCst), 3);
        assert_eq!(pump.peek(), Some(15));
        assert_eq!(pump.take(), Some(15));
        assert_eq!(pump.take(), None);
    }
}
