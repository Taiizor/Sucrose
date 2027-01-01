//! The browser's view on macOS: a child view of the surface's engine view (`DesktopSurface::native_handle`), as large as
//! that view and following it by its autoresizing mask, so the Retina scale and a Span part (`Assignment.picture`, D-075)
//! come from the view and not from the assignment's rectangle. CEF makes the view and closes the browser only when the
//! view is deallocated (`browser_platform_delegate_native_mac.mm`).
//!
//! Every function runs on the main thread, which is the thread of the surface and of CEF, and everything that touches a
//! view runs in an autorelease pool: an autoreleased reference that outlived the call would keep a removed view, and with
//! it the browser, alive.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr::NonNull,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use block2::RcBlock;
use cef::*;
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
    runtime::{NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView, NSWindowWillCloseNotification};
use objc2_foundation::{NSDate, NSNotification, NSNotificationCenter, NSPoint, NSRunLoop};
use sucrose_platform::{
    input::{ClickCounter, HeldButtons, InputEvent, KeyModifiers, KeyStroke, MouseButton, StrokeKind},
    macos::wheel_event,
};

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
    // `None`, or names a live NSView: the surface's engine view, which the renderer keeps until the host is closed, the
    // browser's view, which its superview keeps until [`destroy`] removes it, after which nothing asks for it, or the
    // content view of a DevTools window, which CEF reads from the window at the call and which goes with the window.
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

/// Tells when the window of a DevTools browser is gone. Chromium puts `-[NSWindow close]` into a task of its own
/// (`NativeWidgetNSWindowBridge::CloseWindow`), and inside that call, where AppKit posts `NSWindowWillCloseNotification`,
/// it takes the `Browser` of the window apart. So once a pump call has returned after the notification, both are gone.
pub(super) struct WindowEnd(Arc<AtomicBool>);

impl WindowEnd {
    /// Watches the window `browser` lies in; `None` while it has none.
    pub(super) fn of(browser: &Browser) -> Option<Self> {
        pooled(|| {
            // A DevTools browser gives the content view of its own window.
            let window = browser_view(browser)?.window()?;
            let closed = Arc::new(AtomicBool::new(false));
            let seen = Arc::clone(&closed);
            // The block takes its own observer out: a window closes once.
            let observer = Rc::new(RefCell::new(None::<Retained<ProtocolObject<dyn NSObjectProtocol>>>));
            let own = Rc::clone(&observer);
            let block = RcBlock::new(move |_: NonNull<NSNotification>| {
                seen.store(true, Ordering::SeqCst);
                if let Some(observer) = own.take() {
                    // SAFETY: the token is the one `addObserverForName:object:queue:usingBlock:` gave for this block.
                    unsafe { NSNotificationCenter::defaultCenter().removeObserver((*observer).as_ref()) };
                }
            });
            // SAFETY: the sender is a window, which posts this notification. With no queue the block runs on the posting
            // thread, which for a window is the main thread, the one this runs on ([`view_at`] gave the view). The center
            // does not retain the window.
            let token = unsafe {
                NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                    Some(NSWindowWillCloseNotification),
                    Some(&window),
                    None,
                    &block,
                )
            };
            observer.replace(Some(token));
            Some(Self(closed))
        })
    }

    pub(super) fn gone(&self) -> bool {
        self.0.load(Ordering::SeqCst)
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

/// CEF's name of a button, and the event flag that says it is held.
fn cef_button(button: MouseButton) -> (MouseButtonType, u32) {
    use cef::sys::cef_event_flags_t as Flags;
    match button {
        MouseButton::Left => (MouseButtonType::LEFT, Flags::EVENTFLAG_LEFT_MOUSE_BUTTON.0),
        MouseButton::Right => (MouseButtonType::RIGHT, Flags::EVENTFLAG_RIGHT_MOUSE_BUTTON.0),
        MouseButton::Middle => (MouseButtonType::MIDDLE, Flags::EVENTFLAG_MIDDLE_MOUSE_BUTTON.0),
    }
}

/// The event flags of the buttons that are held.
fn flags(held: HeldButtons) -> u32 {
    [MouseButton::Left, MouseButton::Right, MouseButton::Middle]
        .into_iter()
        .zip(held.held())
        .filter(|&(_, down)| down)
        .fold(0, |flags, (button, _)| flags | cef_button(button).1)
}

/// The pixel `at` of the virtual screen as a point of `view`'s window. `None` for a view in no window.
fn window_point(view: &NSView, at: (i32, i32)) -> Option<NSPoint> {
    let (x, y) = sucrose_platform::macos::screen_point(at);
    Some(view.window()?.convertPointFromScreen(NSPoint::new(x, y)))
}

/// `place`, a point of the window of `view`, as CEF counts in `view`: points from its top-left corner. The view knows
/// where it is, so a 2x display beside a 1x one and one display's part of a Span need no arithmetic of their own.
fn place_in(view: &NSView, place: NSPoint) -> (i32, i32) {
    let point = view.convertPoint_fromView(place, None);
    let bounds = view.bounds();
    let down = if view.isFlipped() {
        point.y - bounds.origin.y
    } else {
        bounds.origin.y + bounds.size.height - point.y
    };
    // `as` saturates.
    ((point.x - bounds.origin.x).floor() as i32, down.floor() as i32)
}

/// Turns the wheel by `delta` whole pixels, positive away from the user, at `place`, a point of the window of `browser`,
/// the browser's view. Not through `send_mouse_wheel_event`: the pinned CEF hands a wheel to Chromium as an event of the
/// buttons (`SendMouseWheelEvent` in `browser_platform_delegate_native_mac.mm` calls `RouteOrProcessMouseEvent`), which
/// cuts the amount off, and the page hears nothing (run 53096052018). So the page's own view gets the event AppKit would
/// give it. CEF's master has the call right; a pin that has it too can go back to the browser host.
fn wheel(browser: &NSView, place: NSPoint, delta: i32) {
    // SAFETY: `superview` is not retained by the view; main thread ([`view_at`] gave the view), and the superview is
    // the surface's engine view, which lives until the host is closed. The result is retained while it is used.
    let parent = unsafe { browser.superview() };
    // `hitTest:` takes a point of the superview and gives no view for a place beside the browser.
    let page = parent.and_then(|parent| browser.hitTest(parent.convertPoint_fromView(place, None)));
    let Some(page) = page else {
        tracing::debug!("no view of the page is under the pointer, an input event is dropped");
        return;
    };
    match wheel_event(place, delta) {
        Some(event) => page.scrollWheel(&event),
        None => tracing::debug!("macOS made no wheel event, an input event is dropped"),
    }
}

/// Whether the first responder of the window of `view`, the browser's view, is that view or one inside it: where
/// Chromium's page view lies while it has the keyboard focus.
fn holds_focus(view: &NSView) -> bool {
    view.window()
        .and_then(|window| window.firstResponder())
        .and_then(|first| first.downcast::<NSView>().ok())
        .is_some_and(|first| first.isDescendantOf(view))
}

/// The CEF event flags of the modifiers of a key.
fn key_flags(held: KeyModifiers) -> u32 {
    use cef::sys::cef_event_flags_t as Flags;
    [
        (held.shift, Flags::EVENTFLAG_SHIFT_DOWN),
        (held.control, Flags::EVENTFLAG_CONTROL_DOWN),
        (held.option, Flags::EVENTFLAG_ALT_DOWN),
        (held.command, Flags::EVENTFLAG_COMMAND_DOWN),
        (held.caps_lock, Flags::EVENTFLAG_CAPS_LOCK_ON),
    ]
    .into_iter()
    .filter(|&(down, _)| down)
    .fold(0, |flags, (_, flag)| flags | flag.0)
}

/// Gives the page one key of macOS. CEF makes an NSEvent of it (`TranslateWebKeyEvent` in
/// `browser_platform_delegate_native_mac.mm`) from the Mac key code, the two characters and the modifiers, from which
/// Chromium reads `key`, `code` and `keyCode`; two characters of 0 mean a modifier. Nothing of the key is logged
/// (T-06-143).
fn send_key(host: &BrowserHost, stroke: &KeyStroke) {
    let (character, unmodified_character) = stroke.engine_characters();
    let event = |type_, character| KeyEvent {
        type_,
        modifiers: key_flags(stroke.modifiers),
        windows_key_code: i32::from(stroke.vk),
        native_key_code: i32::from(stroke.code),
        // Chromium's own events say it of a key with Command (`IsSystemKeyEvent`).
        is_system_key: i32::from(stroke.modifiers.command),
        character,
        unmodified_character,
        ..KeyEvent::default()
    };
    let down = matches!(stroke.kind, StrokeKind::Down | StrokeKind::Modifier { down: true });
    let type_ = if down {
        KeyEventType::KEYDOWN
    } else {
        KeyEventType::KEYUP
    };
    host.send_key_event(Some(&event(type_, character)));
    if let (StrokeKind::Down, Some(typed)) = (stroke.kind, stroke.typed()) {
        host.send_key_event(Some(&event(KeyEventType::CHAR, typed)));
    }
}

/// The forwarded input of a page: real events of Chromium, which reach the page's widget without the window taking part
/// (the wallpaper's window lets the mouse through and never has the keyboard). Moves, buttons and keys go through the
/// browser host, the wheel through the page's view ([`wheel`]).
#[derive(Debug)]
pub(super) struct Input {
    /// The buttons the page was told are down.
    held: Cell<HeldButtons>,
    clicks: Cell<ClickCounter>,
    /// The click count of each button's latest press (left, right, middle), which its release repeats.
    counts: Cell<[u8; 3]>,
    /// The clock of the click count.
    since: Instant,
    /// Whether the browser was given the keyboard focus.
    focused: Cell<bool>,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            held: Cell::default(),
            clicks: Cell::default(),
            counts: Cell::default(),
            since: Instant::now(),
            focused: Cell::default(),
        }
    }
}

impl Input {
    /// The keyboard focus of the page, given inside CEF before its first key: the page's view becomes the first
    /// responder of the wallpaper's window, which is never the key window, and Sucrose does not come to the front. Given
    /// again when the view has lost it, as after a load that made the page's view anew.
    fn focus(&self, browser: &Browser, host: &BrowserHost) {
        if !self.focused.get() || !browser_view(browser).is_some_and(|view| holds_focus(&view)) {
            host.set_focus(1);
            self.focused.set(true);
        }
    }

    /// Tells the page of one event of the mouse or the keyboard.
    pub(super) fn send(&self, browser: &Browser, event: &InputEvent) {
        if matches!(event, InputEvent::KeyStroke(_) | InputEvent::FocusClick) {
            pooled(|| {
                let Some(host) = browser.host() else {
                    return;
                };
                self.focus(browser, &host);
                // The focus click is the focus alone here: no click is made up.
                if let InputEvent::KeyStroke(stroke) = event {
                    send_key(&host, stroke);
                }
            });
            return;
        }
        let Some(at) = event.position() else {
            return;
        };
        pooled(|| {
            let Some(host) = browser.host() else {
                return;
            };
            let found = browser_view(browser).and_then(|view| window_point(&view, at).map(|place| (view, place)));
            let Some((view, place)) = found else {
                // Never the event's place or button (T-04-45).
                tracing::debug!("the browser view is in no window, an input event is dropped");
                return;
            };
            let (x, y) = place_in(&view, place);
            let mouse = |held| MouseEvent {
                x,
                y,
                modifiers: flags(held),
            };
            let mut held = self.held.get();
            match *event {
                InputEvent::MouseMove { .. } => host.send_mouse_move_event(Some(&mouse(held)), 0),
                InputEvent::Button { button, down: true, .. } => {
                    held.press(button);
                    let mut clicks = self.clicks.get();
                    let count = clicks.press(
                        button,
                        (x, y),
                        self.since.elapsed().as_secs_f64(),
                        sucrose_platform::macos::double_click_interval(),
                    );
                    self.clicks.set(clicks);
                    let mut counts = self.counts.get();
                    counts[button as usize] = count;
                    self.counts.set(counts);
                    host.send_mouse_click_event(Some(&mouse(held)), cef_button(button).0, 0, i32::from(count));
                }
                InputEvent::Button {
                    button, down: false, ..
                } => {
                    // A release of a button the page does not hold is dropped.
                    if held.release(button) {
                        let count = self.counts.get()[button as usize];
                        host.send_mouse_click_event(Some(&mouse(held)), cef_button(button).0, 1, i32::from(count));
                    }
                }
                InputEvent::Wheel { delta, .. } => wheel(&view, place, delta),
                // A key of Windows never comes here, and the others were handed on above.
                InputEvent::Key { .. } | InputEvent::FocusClick | InputEvent::KeyStroke(_) => {}
            }
            self.held.set(held);
        });
    }
}
