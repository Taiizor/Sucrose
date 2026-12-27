//! The browser's view on macOS: a child view of the surface's engine view (`DesktopSurface::native_handle`), as large as
//! that view and following it by its autoresizing mask, so the Retina scale and a Span part (`Assignment.picture`, D-075)
//! come from the view and not from the assignment's rectangle. CEF makes the view and closes the browser only when the
//! view is deallocated (`browser_platform_delegate_native_mac.mm`).
//!
//! Every function runs on the main thread, which is the thread of the surface and of CEF, and everything that touches a
//! view runs in an autorelease pool: an autoreleased reference that outlived the call would keep a removed view, and with
//! it the browser, alive.

use std::{
    ffi::c_void,
    thread,
    time::{Duration, Instant},
};

use cef::*;
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView};
use objc2_foundation::{NSDate, NSRunLoop};

use super::{CefError, CefStart, SettingsPaths, utf8};
use crate::loader::{self, Place};

/// The preference of Chromium's error page service. After a main frame failed to load, Chromium asks DNS servers with its
/// own client why, which makes macOS ask whether the app may find devices on the local network.
const ALTERNATE_ERROR_PAGES: &str = "alternate_error_pages.enabled";

/// How long one wait between two pump calls of a loop of this host lasts.
const STEP: Duration = Duration::from_millis(10);

/// What CEF's keyboard handler gets as the OS event (an `NSEvent *`).
pub(super) type OsEvent<'a> = *mut u8;

/// Loads the CEF framework, before which no CEF function exists.
pub(super) fn load_library() -> Result<(), CefError> {
    // `cef::args::Args::new` reads `std::env::args`, which panics on an argument that is not UTF-8.
    if std::env::args_os().any(|argument| argument.to_str().is_none()) {
        return Err(CefError::Initialize("a command line argument is not UTF-8".to_owned()));
    }
    loader::load(Place::Program).map(drop)
}

/// The paths of the CEF settings on macOS: the framework, the bundle that holds it (Sucrose.app, else the side bundle of a
/// build folder) and the program of the helper app CEF starts its processes with. All three come from [`loader::locate`].
pub(super) fn settings_paths(_start: &CefStart) -> Result<SettingsPaths, CefError> {
    let program = std::env::current_exe()
        .and_then(std::path::absolute)
        .map_err(|error| CefError::Load(format!("the program's own path cannot be read: {error}")))?;
    let files = program
        .parent()
        .and_then(|folder| loader::locate(folder, &loader::present))
        .ok_or_else(|| {
            CefError::Load("the CEF framework or its helper app is missing, or the helper app cannot be run".to_owned())
        })?;
    // `<bundle>/Contents/Frameworks/<name>.framework/<name>`: the framework folder is the parent of its library, and the
    // bundle is four steps up.
    let framework = files.framework.parent();
    let bundle = files.framework.ancestors().nth(4);
    let (Some(framework), Some(bundle)) = (framework, bundle) else {
        return Err(CefError::Load("the CEF framework is in no bundle".to_owned()));
    };
    Ok(SettingsPaths {
        browser_subprocess_path: utf8(&files.helper, "helper")?,
        framework_dir_path: utf8(framework, "framework")?,
        main_bundle_path: utf8(bundle, "bundle")?,
    })
}

/// Sets what has to be set on the profile before the browser is made. Call it once CEF's context is ready.
pub(super) fn prepare_context() {
    // CEF refuses the call without a string for the error. An empty one made from text is a string; `CefString::default()`
    // is handed over as null.
    let mut error = CefString::from("");
    let set = request_context_get_global_context().is_some_and(|context| {
        let Some(mut off) = value_create() else {
            return false;
        };
        off.set_bool(0) == 1
            && context.set_preference(
                Some(&CefString::from(ALTERNATE_ERROR_PAGES)),
                Some(&mut off),
                Some(&mut error),
            ) == 1
    });
    if set {
        tracing::debug!(
            preference = ALTERNATE_ERROR_PAGES,
            "Chromium does not ask why a page failed to load"
        );
    } else {
        tracing::warn!(
            preference = ALTERNATE_ERROR_PAGES,
            %error,
            "CEF did not take the preference; macOS may ask about the local network after a page failed to load"
        );
    }
}

/// Runs `start`, the call that starts Chromium, and puts back what the termination signals did before it. Chromium answers
/// them by ending the process with exit code 0, and the service would take a `kill` of the renderer for a clean exit.
pub(super) fn keep_signals<T>(start: impl FnOnce() -> T) -> T {
    sucrose_platform::keep_termination_signals(start)
}

/// Runs `work` in an autorelease pool of its own, which is drained before the call returns.
pub(super) fn pooled<T>(work: impl FnOnce() -> T) -> T {
    autoreleasepool(|_| work())
}

/// Lets the main run loop run for one step between two pump calls, so what AppKit and CEF put on it runs. What
/// libdispatch queues for the main thread meanwhile runs after the current block of that queue has returned.
pub(super) fn wait_step() {
    let started = Instant::now();
    pooled(|| NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(STEP.as_secs_f64())));
    // A run loop with nothing in it returns at once.
    if let Some(rest) = STEP.checked_sub(started.elapsed()) {
        thread::sleep(rest);
    }
}

/// The wait between two pump calls while the browser starts: the same, the run loop hands out what waits for this thread.
pub(super) fn start_step() {
    wait_step();
}

/// The view behind a handle that names one, retained for as long as the result lives. `None` for a null pointer and on
/// any thread but the main one.
fn view_at(pointer: *mut c_void) -> Option<Retained<NSView>> {
    MainThreadMarker::new()?;
    // SAFETY: main thread (checked above), the only thread that may use a view. The pointer is null, which gives
    // `None`, or names a live NSView: the surface's engine view, which the renderer keeps until the host is closed, or
    // the browser's view, which its superview keeps until [`destroy`] removes it, after which nothing asks for it.
    unsafe { Retained::retain(pointer.cast::<NSView>()) }
}

/// The view CEF made for `browser`.
fn browser_view(browser: &Browser) -> Option<Retained<NSView>> {
    view_at(browser.host()?.window_handle())
}

/// Makes `view` as large as the view it lies in and lets it follow that view's size. `false` when it lies in none.
fn fill_parent(view: &NSView) -> bool {
    // SAFETY: `superview` is not retained by the view; main thread ([`view_at`] gave the view), and the superview is
    // the surface's engine view, which lives until the host is closed. The result is retained while it is used.
    let Some(parent) = (unsafe { view.superview() }) else {
        return false;
    };
    view.setFrame(parent.bounds());
    view.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    true
}

/// A length of a view in points as CEF's window info takes it, at least 1.
fn points(length: f64) -> i32 {
    (length.round() as i32).max(1)
}

/// The window info of the browser for the surface view `parent`: a child of that view, as large as it is now. The
/// rectangle of the assignment (physical pixels of the virtual screen) plays no part, the view has the size already.
pub(super) fn window_info(parent: u64, _rect: [i32; 4]) -> Result<WindowInfo, CefError> {
    pooled(|| {
        let view = view_at(parent as usize as *mut c_void)
            .ok_or_else(|| CefError::Window("there is no view for the browser to go into".to_owned()))?;
        let size = view.bounds().size;
        Ok(WindowInfo {
            runtime_style: RuntimeStyle::ALLOY,
            ..WindowInfo::default()
        }
        .set_as_child(
            parent as usize as *mut c_void,
            &Rect {
                x: 0,
                y: 0,
                width: points(size.width),
                height: points(size.height),
            },
        ))
    })
}

/// The window info of the DevTools window: a window of its own (CEF gives it a size), never a child of the wallpaper.
pub(super) fn devtools_window_info() -> WindowInfo {
    WindowInfo {
        runtime_style: RuntimeStyle::ALLOY,
        window_name: CefString::from("Sucrose DevTools"),
        ..WindowInfo::default()
    }
}

/// Puts the browser's view over the whole surface view and shows it.
pub(super) fn show(browser: &Browser) {
    pooled(|| {
        let Some(view) = browser_view(browser) else {
            tracing::warn!("the browser has no view, it cannot be shown");
            return;
        };
        if !fill_parent(&view) {
            tracing::warn!("the browser view lies in no view");
        }
        view.setHidden(false);
        tracing::debug!("browser view shown");
    });
}

/// Hides or shows the browser's view for a Heavy pause and its end.
pub(super) fn set_shown(browser: &Browser, shown: bool) {
    pooled(|| {
        let Some(view) = browser_view(browser) else {
            tracing::warn!(shown, "the browser has no view to hide or show");
            return;
        };
        view.setHidden(!shown);
    });
}

/// Fits the browser's view to the surface view again. The autoresizing mask follows the view already; this covers a
/// change that came without a resize of it. The rectangle plays no part (see [`window_info`]).
pub(super) fn resize(browser: &Browser, _rect: [i32; 4]) -> Result<(), CefError> {
    pooled(|| {
        let view = browser_view(browser).ok_or_else(|| CefError::Window("the browser has no view".to_owned()))?;
        if fill_parent(&view) {
            Ok(())
        } else {
            Err(CefError::Window("the browser view lies in no view".to_owned()))
        }
    })
}

/// Takes the browser's view out of the surface. With `DoClose` answered 1 this is what completes the close: the view is
/// deallocated when the pool is drained, and CEF then ends the browser with `OnBeforeClose`.
pub(super) fn destroy(browser: &Browser) {
    pooled(|| {
        let Some(view) = browser_view(browser) else {
            tracing::debug!("the browser view is already gone");
            return;
        };
        view.removeFromSuperview();
    });
}

/// No input reaches a page on macOS yet (Round D).
#[derive(Debug, Default)]
pub(super) struct Input {}

impl Input {
    /// Always `false`: the message is a Windows one and nothing here takes it.
    pub(super) fn post(&self, _browser: &Browser, _message: u32, _wparam: usize, _lparam: isize) -> bool {
        false
    }
}
