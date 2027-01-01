//! Windows implementation: user identity, monitors, DPI awareness, the message loop and the desktop surface.

mod app;
mod audio_session;
mod autostart;
mod awake;
mod desktop_icons;
mod device;
mod display;
mod elevate;
mod event_loop;
mod foreground;
mod gpu;
pub(crate) mod install;
mod installer;
mod job;
mod known_folders;
mod language;
mod lock_picture;
mod lock_screen;
mod memory;
mod message_box;
mod os_wallpaper;
mod power_override;
mod prereq;
mod press;
mod raw_input;
mod refresh;
mod save_dialog;
mod scheduler;
mod session;
mod surface;
mod thumbnail;
mod tray;
mod trust;
mod url;
mod userinit;

use std::{
    io,
    os::windows::{
        io::{AsRawHandle, BorrowedHandle},
        process::CommandExt,
    },
    path::Path,
    process::{Child, Command},
    sync::OnceLock,
};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use sucrose_core::settings::Backdrop;
use windows::{
    Wdk::System::SystemServices::RtlGetVersion,
    Win32::{
        Foundation::{CloseHandle, HANDLE, HLOCAL, HWND, LocalFree, POINT, RECT},
        Graphics::Dwm::{
            DWM_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMSBT_TABBEDWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
            DwmSetWindowAttribute,
        },
        Graphics::Gdi::ClientToScreen,
        Security::{Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
        System::{
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            Pipes::DisconnectNamedPipe,
            SystemInformation::OSVERSIONINFOW,
            Threading::{CREATE_NO_WINDOW, GetCurrentProcess, GetCurrentThreadId, OpenProcessToken},
        },
        UI::WindowsAndMessaging::{
            GetWindowRect, GetWindowThreadProcessId, SW_HIDE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
            ShowWindow,
        },
    },
    core::PWSTR,
};

use crate::{
    Arch, AutostartState, Capabilities, ElevateError, ElevatedVerb, ForegroundWindow, GpuAdapter, GpuPreference,
    GpuPreferenceChange, MonitorInfo, Platform, PlatformError, SessionSnapshot, SignerInfo, TrustError, VcRedist,
};

pub use app::AppProcess;
pub(crate) use audio_session::audio_session_levels;
pub(crate) use autostart::{autostart_state, disable_autostart, enable_autostart, legacy_entry};
pub(crate) use device::device_names;
pub(crate) use display::init_dpi_awareness;
pub(crate) use elevate::run_elevated_at;
pub use event_loop::{EventLoop, LoopProxy, LoopSignals, LoopTimers};
pub(crate) use foreground::allow_set_foreground;
pub use job::{RendererJob, end_process};
pub(crate) use lock_picture::{read_current_picture, set_lock_picture};
pub(crate) use lock_screen::{
    current_session_id, lock_screen_live, program_files_dir, provider_registered, receive_medium, serve_medium,
    windows_ubr,
};
pub(crate) use memory::memory_detail;
pub(crate) use message_box::{error_sound, show_error_box};
pub(crate) use press::{press_lands_on_desktop, primary_button};
pub(crate) use raw_input::cursor_position;
pub(crate) use refresh::refresh_desktop;
pub(crate) use save_dialog::pick_save_path;
pub use surface::DesktopSurface;
pub use tray::Tray;
pub(crate) use userinit::{run_verb, userinit_value};

pub(crate) struct Current;

impl Platform for Current {
    fn name(&self) -> &'static str {
        "windows"
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            desktop_wallpaper: true,
            embed_application: true,
            fullscreen_detection: true,
            autostart: true,
            scheduler_startup: true,
            priority_startup: true,
            gpu_preference: true,
            window_backdrop: backdrop_supported(windows_build()),
            hidden_window_start: true,
            recycle_bin: true,
            audio_session_volume: true,
            other_audio_detection: true,
            performance_signals: true,
            desktop_icons: true,
            keep_awake: true,
            os_wallpaper: true,
            os_slideshow: true,
            shell_thumbnail: true,
            known_folders: true,
            save_dialog: true,
            lock_screen_live: lock_screen_live(),
            lock_screen_picture: true,
            system_window_buttons: false,
            media_session: true,
        }
    }

    fn user_key(&self) -> Result<String, PlatformError> {
        current_user_sid()
    }

    fn enable_scheduler_task(&self, name: &str, exe: &Path) -> Result<(), PlatformError> {
        scheduler::register(name, exe)
    }

    fn disable_scheduler_task(&self, name: &str) -> Result<(), PlatformError> {
        scheduler::remove(name)
    }

    fn scheduler_task_state(&self, name: &str, exe: &Path) -> AutostartState {
        scheduler::state(name, exe)
    }

    fn scheduler_task_exists(&self, name: &str) -> Result<bool, PlatformError> {
        scheduler::exists(name)
    }

    fn monitors(&self) -> Vec<MonitorInfo> {
        display::monitors()
    }

    fn foreground_window(&self) -> Option<ForegroundWindow> {
        foreground::foreground_window()
    }

    fn session_snapshot(&self) -> Option<SessionSnapshot> {
        Some(session::snapshot())
    }

    fn screen_saver_running(&self) -> Option<bool> {
        session::screen_saver_running()
    }

    fn os_ui_language(&self) -> Option<String> {
        language::os_ui_language()
    }

    fn set_gpu_preference(&self, exe: &Path, preference: GpuPreference) -> Result<GpuPreferenceChange, PlatformError> {
        gpu::set_gpu_preference(exe, preference)
    }

    fn set_window_backdrop(&self, window: &dyn HasWindowHandle, backdrop: Backdrop) -> Result<(), PlatformError> {
        set_window_backdrop(window, backdrop)
    }

    fn hide_window(&self, window: RawWindowHandle) -> Result<(), PlatformError> {
        hide_window(window)
    }

    fn place_client(&self, window: RawWindowHandle, origin: (i32, i32)) -> Result<(), PlatformError> {
        place_client(window, origin)
    }

    fn gpu_adapters(&self) -> Vec<GpuAdapter> {
        gpu::gpu_adapters()
    }

    fn default_gpu_adapter(&self) -> Option<GpuAdapter> {
        gpu::default_gpu_adapter()
    }

    fn vc_redist(&self, arch: Arch) -> Option<VcRedist> {
        prereq::vc_redist(arch)
    }

    fn verify_microsoft_signature(&self, path: &Path) -> Result<SignerInfo, TrustError> {
        trust::verify_microsoft_signature(path)
    }

    fn authenticode_publisher(&self, path: &Path) -> Result<Option<String>, TrustError> {
        trust::authenticode_publisher(path)
    }

    fn open_url(&self, url: &str) -> Result<(), PlatformError> {
        url::open_url(url)
    }

    fn run_installer(&self, path: &Path, args: &str) -> Result<i32, PlatformError> {
        installer::run_installer(path, args)
    }

    fn run_elevated(&self, verb: ElevatedVerb) -> Result<(), ElevateError> {
        elevate::run_elevated(verb)
    }

    fn userinit_state(&self, exe: &Path) -> AutostartState {
        userinit::userinit_state(exe)
    }

    fn userinit_exists(&self, exe: &Path) -> Result<bool, PlatformError> {
        userinit::userinit_exists(exe)
    }

    fn set_process_tree_volume(&self, root_pid: u32, level: f32, muted: bool) -> Result<usize, PlatformError> {
        audio_session::set_process_tree_volume(root_pid, level, muted)
    }

    fn other_audio_playing(&self, own_root: u32) -> Result<bool, PlatformError> {
        audio_session::other_audio_playing(own_root)
    }

    fn desktop_icons_visible(&self) -> Option<bool> {
        desktop_icons::visible()
    }

    fn set_desktop_icons_visible(&self, visible: bool) -> Result<bool, PlatformError> {
        desktop_icons::set_visible(visible)
    }

    fn set_thread_awake(&self, on: bool) -> Result<(), PlatformError> {
        awake::set_thread_awake(on)
    }

    fn system_execution_state(&self) -> Option<u32> {
        awake::system_execution_state()
    }

    fn os_wallpapers(&self) -> Result<Vec<crate::OsWallpaper>, PlatformError> {
        os_wallpaper::wallpapers()
    }

    fn set_os_wallpaper(&self, monitor_path: Option<&str>, file: &Path) -> Result<(), PlatformError> {
        os_wallpaper::set_wallpaper(monitor_path, file)
    }

    fn slideshow_active(&self) -> Option<bool> {
        os_wallpaper::slideshow_active()
    }

    fn shell_thumbnail(&self, path: &Path, max: u32) -> Result<crate::Thumbnail, PlatformError> {
        thumbnail::shell_thumbnail(path, max)
    }

    fn disable_slideshow(&self) -> Result<bool, PlatformError> {
        os_wallpaper::disable_slideshow()
    }

    fn known_folders(&self) -> sucrose_core::guard::KnownFolders {
        known_folders::known_folders()
    }
}

/// Starts `cmd` without a console window. No job object is involved, so the child keeps running when this process
/// ends.
pub(crate) fn spawn_detached(cmd: &mut Command) -> io::Result<Child> {
    cmd.creation_flags(CREATE_NO_WINDOW.0).spawn()
}

/// QueryPerformanceCounter scaled to nanoseconds. The counter is system-wide, so the service and its renderers read
/// comparable values (RESEARCH A4). 0 when the OS refuses, which a caller sees as "no clock".
/// Ends a named pipe connection on the server side: every handle of the pipe instance stops working, so a thread
/// blocked in a read on another handle returns and the client's next operation fails.
pub(crate) fn disconnect_pipe(handle: BorrowedHandle<'_>) -> Result<(), PlatformError> {
    // SAFETY: `handle` is a valid, open pipe handle that is borrowed for the whole call; DisconnectNamedPipe only
    // changes the state of the pipe instance and fails (reported below) for a handle that is not a server end.
    unsafe { DisconnectNamedPipe(HANDLE(handle.as_raw_handle())) }.map_err(|error| PlatformError::Failed {
        context: "pipe disconnect",
        message: error.to_string(),
    })
}

pub(crate) fn monotonic_ns() -> u64 {
    static FREQUENCY: OnceLock<i64> = OnceLock::new();
    let frequency = *FREQUENCY.get_or_init(|| {
        let mut frequency = 0_i64;
        // SAFETY: `frequency` is a valid out pointer for the duration of the call.
        match unsafe { QueryPerformanceFrequency(&mut frequency) } {
            Ok(()) => frequency,
            Err(_) => 0,
        }
    });
    let mut counter = 0_i64;
    // SAFETY: `counter` is a valid out pointer for the duration of the call.
    if frequency <= 0 || unsafe { QueryPerformanceCounter(&mut counter) }.is_err() || counter < 0 {
        return 0;
    }
    let nanoseconds = i128::from(counter) * 1_000_000_000 / i128::from(frequency);
    u64::try_from(nanoseconds).unwrap_or(u64::MAX)
}

fn os_error(context: &'static str, error: &windows::core::Error) -> PlatformError {
    PlatformError::Os {
        context,
        code: error.code().0,
    }
}

/// Closes a process token handle when dropped.
struct Token(HANDLE);

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful OpenProcessToken and is closed exactly once, here.
        // A failed close cannot be acted on.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The account SID of the user this process runs as, in the `S-1-5-21-...` string form.
fn current_user_sid() -> Result<String, PlatformError> {
    let mut handle = HANDLE::default();
    // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing, and `handle` is a valid out pointer.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut handle) }
        .map_err(|e| os_error("OpenProcessToken", &e))?;
    let token = Token(handle);

    // First call: ask how many bytes TOKEN_USER needs (it fails with ERROR_INSUFFICIENT_BUFFER by design).
    let mut needed = 0_u32;
    // SAFETY: a null buffer with length 0 is the documented way to query the required size; `needed` is valid.
    let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &mut needed) };
    if needed == 0 {
        return Err(PlatformError::Os {
            context: "GetTokenInformation (size)",
            code: 0,
        });
    }

    // u64 elements keep the buffer 8-byte aligned, which TOKEN_USER requires.
    let mut buffer = vec![0_u64; (needed as usize).div_ceil(8)];
    // SAFETY: `buffer` is at least `needed` bytes, writable and aligned for TOKEN_USER; `needed` is a valid out pointer.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
    }
    .map_err(|e| os_error("GetTokenInformation", &e))?;

    // SAFETY: the call above filled `buffer` with a TOKEN_USER whose SID points inside the same buffer, which
    // stays alive until the end of this function.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut wide = PWSTR::null();
    // SAFETY: `sid` is a valid SID (see above) and `wide` is a valid out pointer.
    unsafe { ConvertSidToStringSidW(sid, &mut wide) }.map_err(|e| os_error("ConvertSidToStringSidW", &e))?;
    // SAFETY: on success `wide` points to a NUL-terminated UTF-16 string allocated with LocalAlloc.
    let text = unsafe { wide.to_string() };
    // SAFETY: the string was allocated by ConvertSidToStringSidW for us to free with LocalFree, once.
    unsafe { LocalFree(Some(HLOCAL(wide.0.cast()))) };
    text.map_err(|_| PlatformError::Os {
        context: "ConvertSidToStringSidW (text)",
        code: 0,
    })
}

/// The first Windows build whose window backdrops (Mica and Tabbed) the window system draws: Windows 11 22H2.
const BACKDROP_MIN_BUILD: u32 = 22621;

/// Whether Windows build `build` can show a window backdrop.
fn backdrop_supported(build: u32) -> bool {
    build >= BACKDROP_MIN_BUILD
}

/// The DWM system backdrop type for `backdrop`. Acrylic is drawn through GPUI's accent policy, so DWM draws nothing
/// for it, the same as for None. No wildcard: a new setting must be placed here.
fn system_backdrop_type(backdrop: Backdrop) -> DWM_SYSTEMBACKDROP_TYPE {
    match backdrop {
        Backdrop::None | Backdrop::Acrylic => DWMSBT_NONE,
        Backdrop::Mica => DWMSBT_MAINWINDOW,
        Backdrop::Tabbed => DWMSBT_TABBEDWINDOW,
    }
}

/// Sets the DWM system backdrop type of `window` for `backdrop`. The handle is read first, then the build is checked,
/// so a window without a handle gives the same answer on every Windows build.
fn set_window_backdrop(window: &dyn HasWindowHandle, backdrop: Backdrop) -> Result<(), PlatformError> {
    let handle = window.window_handle().map_err(|error| PlatformError::Failed {
        context: "window handle",
        message: error.to_string(),
    })?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return Err(PlatformError::Unsupported("window backdrop on a non-Win32 window"));
    };
    let hwnd = HWND(handle.hwnd.get() as *mut core::ffi::c_void);
    if !backdrop_supported(windows_build()) {
        return Err(PlatformError::Unsupported("window backdrop"));
    }
    let kind = system_backdrop_type(backdrop);
    // SAFETY: `hwnd` comes from the live window borrowed for this call; the pointer refers to a local
    // DWM_SYSTEMBACKDROP_TYPE that outlives the call and the size passed is exactly its size, as
    // DWMWA_SYSTEMBACKDROP_TYPE requires; the call keeps no pointer.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&raw const kind).cast(),
            u32::try_from(size_of::<DWM_SYSTEMBACKDROP_TYPE>()).unwrap_or(0),
        )
    }
    .map_err(|error| os_error("setting the window's system backdrop type", &error))
}

/// The window `window` names when it is a Win32 window of the calling thread. A window of another kind is
/// [`PlatformError::Unsupported`] with `unsupported`; a window of another thread, or one that no longer exists, is
/// [`PlatformError::Failed`] with `context`.
fn own_window(
    window: RawWindowHandle,
    unsupported: &'static str,
    context: &'static str,
) -> Result<HWND, PlatformError> {
    let RawWindowHandle::Win32(handle) = window else {
        return Err(PlatformError::Unsupported(unsupported));
    };
    let hwnd = HWND(handle.hwnd.get() as *mut core::ffi::c_void);
    // SAFETY: the call accepts any value, answering 0 for one that names no window; no pointer is passed.
    let owner = unsafe { GetWindowThreadProcessId(hwnd, None) };
    // SAFETY: the call has no preconditions.
    if owner != unsafe { GetCurrentThreadId() } {
        return Err(PlatformError::Failed {
            context,
            message: "not a window of the calling thread".to_owned(),
        });
    }
    Ok(hwnd)
}

/// Hides `window` with `ShowWindow`, which on the owning thread delivers its messages before it returns.
fn hide_window(window: RawWindowHandle) -> Result<(), PlatformError> {
    let hwnd = own_window(window, "hiding a non-Win32 window", "hiding a window")?;
    // SAFETY: `hwnd` names a window of the calling thread, so its window procedure runs on this thread inside the call;
    // no pointer is passed. The returned value only says whether the window was visible before.
    let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
    Ok(())
}

/// Where a window whose top-left corner is at `window` must go so that its client area, whose top-left corner is at
/// `client` now, starts at `target`: the window moves by what the client misses. All in screen pixels.
fn moved_window_origin(window: (i32, i32), client: (i32, i32), target: (i32, i32)) -> (i32, i32) {
    (
        window.0.saturating_add(target.0.saturating_sub(client.0)),
        window.1.saturating_add(target.1.saturating_sub(client.1)),
    )
}

/// Moves `window` with `SetWindowPos` so that its client area starts at `origin` (screen pixels), keeping its size,
/// z-order and activation. The frame is measured (`GetWindowRect` against `ClientToScreen`), so a frame that is not the
/// same on every side, as on a window whose title bar the app draws, still lands the client exactly.
fn place_client(window: RawWindowHandle, origin: (i32, i32)) -> Result<(), PlatformError> {
    let hwnd = own_window(window, "placing a non-Win32 window", "placing a window")?;
    let mut frame = RECT::default();
    // SAFETY: `hwnd` names a window of the calling thread; the pointer refers to a live, writable local RECT that the call
    // only fills and does not keep.
    unsafe { GetWindowRect(hwnd, &raw mut frame) }.map_err(|error| os_error("reading the window rectangle", &error))?;
    let mut client = POINT::default();
    // SAFETY: `hwnd` names a window of the calling thread; the pointer refers to a live, writable local POINT, the client
    // origin (0, 0), that the call converts to screen pixels in place and does not keep.
    if !unsafe { ClientToScreen(hwnd, &raw mut client) }.as_bool() {
        return Err(PlatformError::Failed {
            context: "placing a window",
            message: "the client area has no screen position".to_owned(),
        });
    }
    let (left, top) = moved_window_origin((frame.left, frame.top), (client.x, client.y), origin);
    if (left, top) == (frame.left, frame.top) {
        return Ok(());
    }
    // SAFETY: `hwnd` names a window of the calling thread, so its window procedure runs on this thread inside the call;
    // no pointer is passed, and SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE leave the size, z-order and activation alone.
    unsafe { SetWindowPos(hwnd, None, left, top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) }
        .map_err(|error| os_error("moving a window", &error))
}

/// The build number of this Windows, or 0 when the OS does not answer. `RtlGetVersion` is the call the window system
/// itself makes: unlike `GetVersionEx` it is not shimmed by an application manifest.
pub(crate) fn windows_build() -> u32 {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: u32::try_from(size_of::<OSVERSIONINFOW>()).unwrap_or(0),
        ..OSVERSIONINFOW::default()
    };
    // SAFETY: `info` is a live, writable OSVERSIONINFOW whose `dwOSVersionInfoSize` is its real size, which is all
    // `RtlGetVersion` requires; the call only fills the struct and keeps no pointer.
    let status = unsafe { RtlGetVersion(&mut info) };
    if status.is_ok() { info.dwBuildNumber } else { 0 }
}

#[cfg(test)]
mod tests {
    use raw_window_handle::{HandleError, Win32WindowHandle, WindowHandle, XlibWindowHandle};
    use windows::{
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GWL_STYLE, GetWindowLongW, WINDOW_EX_STYLE, WS_CHILD, WS_OVERLAPPEDWINDOW,
            WS_POPUP, WS_VISIBLE,
        },
        core::w,
    };

    use super::*;

    #[test]
    fn backdrop_needs_windows_11_22h2() {
        assert_eq!(BACKDROP_MIN_BUILD, 22621);
        assert!(!backdrop_supported(0));
        assert!(!backdrop_supported(19045), "Windows 10 22H2");
        assert!(!backdrop_supported(22000), "Windows 11 21H2");
        assert!(!backdrop_supported(22620));
        assert!(backdrop_supported(22621), "Windows 11 22H2");
        assert!(backdrop_supported(26100), "Windows 11 24H2");
    }

    /// A window without a native handle, as the headless test platform of GPUI reports.
    struct NoHandle;

    impl HasWindowHandle for NoHandle {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            Err(HandleError::NotSupported)
        }
    }

    #[test]
    fn backdrop_type_maps_every_setting() {
        assert_eq!(system_backdrop_type(Backdrop::None), DWMSBT_NONE);
        assert_eq!(system_backdrop_type(Backdrop::Acrylic), DWMSBT_NONE);
        assert_eq!(system_backdrop_type(Backdrop::Mica), DWMSBT_MAINWINDOW);
        assert_eq!(system_backdrop_type(Backdrop::Tabbed), DWMSBT_TABBEDWINDOW);
    }

    /// A window of the built-in STATIC class (no window procedure of ours), a child of `parent` when given. The child
    /// has `WS_VISIBLE` and its parent has not, so nothing of either is ever on screen.
    fn static_window(parent: Option<HWND>) -> HWND {
        let style = if parent.is_some() {
            WS_CHILD | WS_VISIBLE
        } else {
            WS_POPUP
        };
        // SAFETY: a system class and literal strings; no menu, instance or creation data.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                None,
                style,
                0,
                0,
                10,
                10,
                parent,
                None,
                None,
                None,
            )
        }
        .expect("a STATIC window")
    }

    fn raw_handle(hwnd: HWND) -> RawWindowHandle {
        let value = std::num::NonZeroIsize::new(hwnd.0 as isize).expect("a window handle is not null");
        RawWindowHandle::Win32(Win32WindowHandle::new(value))
    }

    fn has_visible_style(hwnd: HWND) -> bool {
        // SAFETY: `hwnd` is a live window of this test; the call returns the style bits and keeps no pointer.
        let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) };
        style as u32 & WS_VISIBLE.0 != 0
    }

    #[test]
    fn hide_window_hides_a_window_of_this_thread_and_no_other_threads_window() {
        let parent = static_window(None);
        let child = static_window(Some(parent));
        let window = raw_handle(child);
        assert!(has_visible_style(child));

        let value = child.0 as isize;
        let elsewhere = std::thread::spawn(move || {
            let value = std::num::NonZeroIsize::new(value).expect("a window handle is not null");
            Current.hide_window(RawWindowHandle::Win32(Win32WindowHandle::new(value)))
        })
        .join()
        .expect("the other thread ran");
        assert!(matches!(elsewhere, Err(PlatformError::Failed { .. })), "{elsewhere:?}");
        assert!(has_visible_style(child), "another thread's call changes nothing");

        Current.hide_window(window).expect("a window of this thread");
        assert!(!has_visible_style(child));
        Current
            .hide_window(window)
            .expect("hiding a hidden window does nothing");

        // SAFETY: `parent` was created by this thread and is destroyed once, with its child.
        unsafe { DestroyWindow(parent) }.expect("destroy the test windows");
        assert!(
            matches!(Current.hide_window(window), Err(PlatformError::Failed { .. })),
            "a window that no longer exists"
        );
    }

    /// A hidden top-level window with a caption and a sizing frame, of the built-in STATIC class: the system puts its
    /// client area inside the frame, lower than the window's top by the caption. Never shown.
    fn framed_window() -> HWND {
        // SAFETY: a system class and literal strings; no parent, menu, instance or creation data.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                None,
                WS_OVERLAPPEDWINDOW,
                40,
                60,
                300,
                200,
                None,
                None,
                None,
                None,
            )
        }
        .expect("a STATIC window")
    }

    fn window_rect(hwnd: HWND) -> RECT {
        let mut rect = RECT::default();
        // SAFETY: `hwnd` is a live window of this test; the pointer refers to a local RECT the call only fills.
        unsafe { GetWindowRect(hwnd, &raw mut rect) }.expect("the window rectangle");
        rect
    }

    fn client_origin(hwnd: HWND) -> (i32, i32) {
        let mut origin = POINT::default();
        // SAFETY: `hwnd` is a live window of this test; the pointer refers to a local POINT the call converts in place.
        assert!(unsafe { ClientToScreen(hwnd, &raw mut origin) }.as_bool());
        (origin.x, origin.y)
    }

    #[test]
    fn moved_window_origin_moves_the_window_by_what_the_client_misses() {
        // Debug session first-editor-window-4px-off: GPUI put the window at (1496, 532) and its client at (1504, 532),
        // 4 px above the requested (1504, 536), because the app-drawn title bar leaves no frame above the client.
        assert_eq!(moved_window_origin((1496, 532), (1504, 532), (1504, 536)), (1496, 536));
        assert_eq!(
            moved_window_origin((1496, 536), (1504, 536), (1504, 536)),
            (1496, 536),
            "a client in place"
        );
        // A system-drawn frame (8 px sides, 31 px caption) on a monitor left of and above the primary one.
        assert_eq!(
            moved_window_origin((-1928, -100), (-1920, -69), (-1900, -60)),
            (-1908, -91)
        );
        assert_eq!(
            moved_window_origin((i32::MAX, 0), (0, 0), (10, 0)),
            (i32::MAX, 0),
            "no overflow"
        );
    }

    #[test]
    fn place_client_puts_the_client_area_on_the_origin_and_keeps_the_size() {
        let hwnd = framed_window();
        let window = raw_handle(hwnd);
        let before = window_rect(hwnd);
        assert_ne!(
            client_origin(hwnd),
            (before.left, before.top),
            "the frame lies above and left of the client"
        );

        Current
            .place_client(window, (500, 300))
            .expect("a window of this thread");
        assert_eq!(client_origin(hwnd), (500, 300));
        let after = window_rect(hwnd);
        assert_eq!(
            (after.right - after.left, after.bottom - after.top),
            (before.right - before.left, before.bottom - before.top),
            "the size is kept"
        );
        Current.place_client(window, (500, 300)).expect("a client in place");
        assert_eq!(window_rect(hwnd), after);
        Current.place_client(window, (-1500, 80)).expect("a negative origin");
        assert_eq!(client_origin(hwnd), (-1500, 80));

        let value = hwnd.0 as isize;
        let elsewhere = std::thread::spawn(move || {
            let value = std::num::NonZeroIsize::new(value).expect("a window handle is not null");
            Current.place_client(RawWindowHandle::Win32(Win32WindowHandle::new(value)), (0, 0))
        })
        .join()
        .expect("the other thread ran");
        assert!(matches!(elsewhere, Err(PlatformError::Failed { .. })), "{elsewhere:?}");
        assert_eq!(
            client_origin(hwnd),
            (-1500, 80),
            "another thread's call changes nothing"
        );

        // SAFETY: `hwnd` was created by this thread and is destroyed once.
        unsafe { DestroyWindow(hwnd) }.expect("destroy the test window");
        assert!(
            matches!(Current.place_client(window, (0, 0)), Err(PlatformError::Failed { .. })),
            "a window that no longer exists"
        );
    }

    #[test]
    fn place_client_refuses_a_window_that_is_not_win32() {
        let window = RawWindowHandle::Xlib(XlibWindowHandle::new(1));

        let result = Current.place_client(window, (0, 0));

        assert!(matches!(result, Err(PlatformError::Unsupported(_))), "{result:?}");
    }

    #[test]
    fn set_window_backdrop_refuses_a_window_without_a_handle() {
        let result = Current.set_window_backdrop(&NoHandle, Backdrop::Mica);

        assert!(
            matches!(
                result,
                Err(PlatformError::Failed {
                    context: "window handle",
                    ..
                })
            ),
            "{result:?}"
        );
    }

    #[test]
    fn windows_reports_that_it_can_embed_an_application() {
        assert!(Current.capabilities().embed_application);
    }

    #[test]
    fn windows_reports_that_a_window_can_start_hidden() {
        assert!(Current.capabilities().hidden_window_start);
    }

    #[test]
    fn windows_lets_the_app_draw_its_window_buttons() {
        assert!(!Current.capabilities().system_window_buttons);
    }

    #[test]
    fn the_audio_session_volume_is_reported_and_a_process_that_plays_nothing_changes_no_session() {
        assert!(Current.capabilities().audio_session_volume);
        assert!(Current.capabilities().other_audio_detection);
        let _serial = audio_session::SESSION_TESTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        // This test process plays no sound: the call is no error. A session an earlier test of this process opened may
        // outlive its stream for a moment, so the number of changed sessions is not asserted.
        let changed = Current.set_process_tree_volume(std::process::id(), 1.0, false);

        assert!(changed.is_ok(), "{changed:?}");
    }

    #[test]
    fn process_id_zero_is_never_a_root_of_the_audio_call() {
        assert!(Current.set_process_tree_volume(0, 0.5, false).is_err());
    }

    #[test]
    fn windows_reports_both_the_picture_and_the_slideshow() {
        let capabilities = Current.capabilities();

        assert!(capabilities.os_wallpaper, "Background Image");
        assert!(capabilities.os_slideshow, "the slideshow row and its checkbox");
    }

    #[test]
    fn this_windows_reports_a_build() {
        assert!(windows_build() >= 10_000, "{}", windows_build());
    }

    #[test]
    fn the_clock_advances_and_is_in_nanoseconds() {
        let first = monotonic_ns();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let second = monotonic_ns();

        assert!(first > 0);
        let elapsed = second - first;
        assert!((15_000_000..2_000_000_000).contains(&elapsed), "{elapsed}");
    }

    #[test]
    fn the_user_key_is_an_account_sid() {
        let key = Current.user_key().expect("user key");

        assert!(key.starts_with("S-1-5-"), "{key}");
        assert!(key.chars().all(|c| c.is_ascii_digit() || c == 'S' || c == '-'), "{key}");
    }
}
