//! The browser's window on Windows: a child window of the desktop surface, made hidden and not activating, shown once
//! Chromium's widget has lost its sizing frame, moved and sized with the surface, hidden with the widget for a Heavy pause
//! and destroyed to complete the close. Every function runs on the thread that made the surface and runs CEF.

use std::{cell::Cell, path::Path, thread, time::Duration};

use cef::*;
use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT, WPARAM},
    System::LibraryLoader::LoadLibraryW,
    UI::WindowsAndMessaging::{
        DestroyWindow, DispatchMessageW, FindWindowExW, GWL_STYLE, GetClientRect, GetWindowLongPtrW, GetWindowRect,
        IsWindow, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, PostMessageW, PostQuitMessage, QS_ALLINPUT,
        SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, WM_QUIT, WS_EX_NOACTIVATE, WS_THICKFRAME,
        WS_VISIBLE,
    },
};
use windows::core::{PCWSTR, w};

use super::{CefError, CefStart, SettingsPaths, browser_size, utf8};

/// What CEF's keyboard handler gets as the OS event.
pub(super) type OsEvent<'a> = Option<&'a mut cef::sys::MSG>;

/// Loads `libcef.dll` from beside this executable, so that a missing or broken file is an error value:
/// the delay-load helper would raise an exception in the first CEF call instead. The handle stays loaded, and the
/// delay-load finds the module by name.
pub(super) fn load_library() -> Result<(), CefError> {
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

/// The paths of the CEF settings on Windows: CEF starts its processes from this program (D-036) and finds the rest beside
/// `libcef.dll`.
pub(super) fn settings_paths(start: &CefStart) -> Result<SettingsPaths, CefError> {
    Ok(SettingsPaths {
        browser_subprocess_path: utf8(&start.subprocess_path, "subprocess")?,
        framework_dir_path: String::new(),
        main_bundle_path: String::new(),
    })
}

/// Nothing: CEF's context is ready when `CefInitialize` returns, and no preference is set.
pub(super) fn prepare_context() {}

/// What the call that starts Chromium runs in; Windows has no signals it could take over.
pub(super) fn keep_signals<T>(start: impl FnOnce() -> T) -> T {
    start()
}

/// What a function of this module runs in; Windows needs nothing around it.
pub(super) fn pooled<T>(work: impl FnOnce() -> T) -> T {
    work()
}

/// The wait between two pump calls of the close loop.
pub(super) fn wait_step() {
    thread::sleep(Duration::from_millis(10));
}

/// How many messages [`start_step`] hands out before CEF gets its next turn.
const START_STEP_MESSAGES: usize = 100;

/// The wait between two pump calls while the browser starts. The first start of a new program can take many seconds, and
/// the surface is a window inside the shell's: what Windows has for this thread's windows is handed out meanwhile, as the
/// renderer's loop does it, so that nobody waits for them.
pub(super) fn start_step() {
    // SAFETY: no handle is waited for (an empty list is allowed); the call ends when a message arrives or the time is up
    // and only reads this thread's own queue state.
    let _ = unsafe { MsgWaitForMultipleObjects(None, false, 10, QS_ALLINPUT) };
    let mut message = MSG::default();
    // Not without an end: a window that never stops asking to be painted must not outlast the caller's time limit.
    for _ in 0..START_STEP_MESSAGES {
        // SAFETY: `message` is a valid out pointer; no window handle takes the messages of every window of this thread.
        if !unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            return;
        }
        if message.message == WM_QUIT {
            // SAFETY: a plain integer; the loop that runs after the start still has to see it.
            unsafe { PostQuitMessage(message.wParam.0 as i32) };
            return;
        }
        // SAFETY: `message` was filled by PeekMessageW just above.
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// The window info of the browser for the surface `parent` with the rectangle `rect` (left, top, right, bottom).
pub(super) fn window_info(parent: u64, rect: [i32; 4]) -> Result<WindowInfo, CefError> {
    let (width, height) = browser_size(rect);
    // SAFETY-free: the handle is only an identifier CEF passes to Win32.
    let parent = cef::sys::HWND(parent as usize as *mut cef::sys::HWND__);
    Ok(wallpaper_window_info(parent, width, height))
}

/// The window info of the DevTools window: a window of its own, never a child of the wallpaper.
pub(super) fn devtools_window_info() -> WindowInfo {
    WindowInfo {
        runtime_style: RuntimeStyle::ALLOY,
        ..WindowInfo::default()
    }
    .set_as_popup(cef::sys::HWND(std::ptr::null_mut()), "Sucrose DevTools")
}

/// Tells when the window of a DevTools browser is gone. Chromium destroys the window in a task of its own after the close
/// (`HWNDMessageHandler::Close`) and takes the `Browser` of the window apart while it is destroyed.
pub(super) struct WindowEnd {
    /// The window's handle as a number: it is only asked about, from any thread.
    window: usize,
}

impl WindowEnd {
    /// Watches the window of `browser`; `None` while it has none.
    pub(super) fn of(browser: &Browser) -> Option<Self> {
        let window = browser.host()?.window_handle().0 as usize;
        (window != 0).then_some(Self { window })
    }

    pub(super) fn gone(&self) -> bool {
        // SAFETY: IsWindow takes any value and only says whether it names a window.
        !unsafe { IsWindow(Some(HWND(self.window as *mut _))) }.as_bool()
    }
}

/// The window info of the wallpaper browser: a child of the desktop surface at 0,0, `width` x `height`, created
/// hidden and shown by [`show`] once CEF has made it, and with `WS_EX_NOACTIVATE`.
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
pub(super) fn show(browser: &Browser) {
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

/// Hides or shows the browser window of `browser` for a Heavy pause and its end, with Chromium's widget in it
/// ([`set_windows_shown`]).
pub(super) fn set_shown(browser: &Browser, shown: bool) {
    let Some(host) = browser.host() else { return };
    let window = HWND(host.window_handle().0.cast());
    let widget = chromium_widget(window);
    if shown && widget.is_none() {
        tracing::warn!("the browser window has no Chromium widget; the page may stay hidden after the resume");
    }
    set_windows_shown(window, widget, shown);
}

/// Moves the browser window onto the surface rectangle (left, top, right, bottom; physical pixels), to 0,0 of its parent
/// and the size of the rectangle.
pub(super) fn resize(browser: &Browser, rect: [i32; 4]) -> Result<(), CefError> {
    let host = browser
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

/// Destroys the browser's own window, a child of the desktop surface. With `DoClose` answered 1 this is what
/// completes the close: CEF sees the window go, destroys the browser and calls `OnBeforeClose`.
pub(super) fn destroy(browser: &Browser) {
    let Some(host) = browser.host() else { return };
    let window = HWND(host.window_handle().0.cast());
    // SAFETY: the window is this browser's own window, which CEF created on this thread (the thread that runs CEF
    // with the external message pump), so DestroyWindow may destroy it here; it validates the handle and fails for
    // a window that is gone, which only means the close already happened.
    if let Err(error) = unsafe { DestroyWindow(window) } {
        tracing::debug!(%error, "the browser window is already gone");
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
fn set_windows_shown(window: HWND, widget: Option<HWND>, shown: bool) {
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

/// One of the two windows [`set_windows_shown`] hides or shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// The browser window CEF made as a child of the surface.
    Window,
    /// Chromium's widget window inside it.
    Widget,
}

/// The order in which [`set_windows_shown`] changes the two windows. A widget shown inside a browser window that is still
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

/// The forwarded input of a page: it goes to Chromium's widget window as the legacy messages.
#[derive(Debug, Default)]
pub(super) struct Input {
    /// The Chromium widget window that gets the forwarded input messages (0 until found).
    target: Cell<isize>,
    /// Whether the missing widget was already reported.
    target_missing_logged: Cell<bool>,
}

impl Input {
    /// The Chromium widget of this browser: the child `Chrome_WidgetWin_0` of the browser window, else
    /// `Chrome_WidgetWin_1`, as the legacy app finds it. Only this browser's own window is searched (T-04-46).
    fn target(&self, browser: &Browser) -> Option<isize> {
        let cached = self.target.get();
        if cached != 0 {
            return Some(cached);
        }
        let host = browser.host()?;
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

    /// Posts one legacy input message to the Chromium widget of `browser`; `false` when there is no such window (yet)
    /// or the post failed.
    pub(super) fn post(&self, browser: &Browser, message: u32, wparam: usize, lparam: isize) -> bool {
        let Some(target) = self.target(browser) else {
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
}

#[cfg(test)]
mod tests {
    use super::*;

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

        set_windows_shown(window, Some(widget), false);
        let hidden = (visible(window), visible(widget));
        set_windows_shown(window, Some(widget), true);
        let shown = (visible(window), visible(widget));
        set_windows_shown(window, None, false);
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
