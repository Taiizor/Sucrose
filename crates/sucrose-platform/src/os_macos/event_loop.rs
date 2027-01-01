//! The message loop on macOS: NSApplication's run loop on the process main thread, the only thread AppKit allows.
//!
//! The OS calls back without any reference to the loop, so the handler of [`EventLoop::run`] sits in a slot of the main
//! thread ([`Delivery`]). Timers are `CFRunLoopTimer`s of the main run loop. Wake and quit cross threads through the
//! main dispatch queue. That queue is serial and is not drained again while one of its blocks runs, so a run loop
//! nested inside the handler may see timers but no wake or quit before the outer call returns.
//!
//! What the OS announces to every process is observed as long as the loop exists, because no setting turns it off: a
//! display change ([`LoopEvent::DisplayChanged`], one or several per change, so the receiver debounces) and a quit
//! request through the application delegate (a log out, restart or shutdown is [`LoopEvent::EndSession`], any other
//! one [`LoopEvent::Quit`]), and opening the app while it runs is [`LoopEvent::Reopen`] through the same delegate.
//! SIGTERM is [`LoopEvent::Quit`] only for a loop that asked for it
//! ([`EventLoop::quit_on_termination`]). The loop itself ends with `stop:`, never with `terminate:`, so its own end
//! does not pass the delegate.

use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    mem, ptr,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Instant,
};

use dispatch2::{_dispatch_source_type_signal, DispatchObject, DispatchQueue, DispatchRetained, DispatchSource};
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate,
    NSApplicationDidChangeScreenParametersNotification, NSApplicationTerminateReply, NSEvent, NSEventModifierFlags,
    NSEventType, NSWorkspaceWillPowerOffNotification,
};
use objc2_core_foundation::{
    CFAbsoluteTimeGetCurrent, CFRetained, CFRunLoop, CFRunLoopTimer, CFRunLoopTimerContext, kCFRunLoopCommonModes,
    kCFRunLoopDefaultMode,
};
use objc2_core_graphics::CGSessionCopyCurrentDictionary;
use objc2_foundation::NSPoint;

use super::{
    application,
    input::{self, KeyTap, MouseMonitors},
    observers::{Center, Observer},
    permission,
    session::{self, LoopSignals},
};
use crate::{
    Flow, LoopEnd, LoopEvent, Permission, PermissionState, PlatformError,
    delivery::{Delivery, timer_seconds},
    session_mac::on_terminate,
};

/// The handler of [`EventLoop::run`]; the lifetime of what it borrows is erased there.
type Handler = Box<dyn FnMut(LoopEvent) -> Flow>;

thread_local! {
    /// Only the main thread's copy is ever used.
    static DELIVERY: Delivery<Handler> = const { Delivery::new() };
    /// The running timers by id, on the main thread.
    static TIMERS: RefCell<HashMap<u32, CFRetained<CFRunLoopTimer>>> = RefCell::new(HashMap::new());
}

/// When the workspace last announced a log out, restart or shutdown since the loop was made. Set on the thread that
/// posts the notice, read on the main thread.
static POWER_OFF: Mutex<Option<Instant>> = Mutex::new(None);

fn power_off_notice() -> MutexGuard<'static, Option<Instant>> {
    POWER_OFF.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Hands `event` to the handler; only on the main thread.
pub(super) fn deliver(event: LoopEvent) {
    // A pool for each event: a timer's or a dispatched block's callout is no AppKit event, so nothing else is sure to
    // drain what it autoreleases before the next input arrives.
    autoreleasepool(|_| {
        if DELIVERY.with(|delivery| delivery.deliver(event)) == Flow::Exit {
            stop_application();
        }
    });
}

/// Makes `-[NSApplication run]` return.
fn stop_application() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    // An open menu of the menu bar icon would hold the loop until the person closed it.
    let menu = super::tray::close_menu();
    application::shared(mtm).stop(None);
    post_empty_event(mtm);
    if menu {
        // The menu that was closing may have taken that event, and a press that is no event (the keyboard's, VoiceOver's)
        // leaves none behind: one more is posted once the loop is back in its default mode, after the menu.
        post_empty_event_in_default_mode();
    }
}

/// `stop:` only sets a flag that `run` reads after it has handled an event. A timer or a dispatched block is no event,
/// so one that does nothing is posted to the front of the queue.
fn post_empty_event(mtm: MainThreadMarker) {
    let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::ApplicationDefined,
        NSPoint::new(0.0, 0.0),
        NSEventModifierFlags(0),
        0.0,
        0,
        None,
        0,
        0,
        0,
    );
    match event {
        Some(event) => application::shared(mtm).postEvent_atStart(&event, true),
        None => tracing::error!("cannot make the event that ends the message loop"),
    }
}

/// The callout of the one-time timer of [`post_empty_event_in_default_mode`].
extern "C-unwind" fn post_after_menu(_timer: *mut CFRunLoopTimer, _info: *mut c_void) {
    if let Some(mtm) = MainThreadMarker::new() {
        post_empty_event(mtm);
    }
}

/// [`post_empty_event`] as soon as the main run loop runs in its default mode, which it does not while a menu is open.
fn post_empty_event_in_default_mode() {
    // SAFETY: no allocator means the default one; the callout has the signature of CFRunLoopTimerCallBack and reads no
    // `info`, so there is no context.
    let timer = unsafe {
        CFRunLoopTimer::new(
            None,
            CFAbsoluteTimeGetCurrent(),
            0.0,
            0,
            0,
            Some(post_after_menu),
            ptr::null_mut(),
        )
    };
    // SAFETY: a constant of CoreFoundation, set before any code of the process runs and never written again.
    let mode = unsafe { kCFRunLoopDefaultMode };
    if let (Some(timer), Some(run_loop)) = (timer, CFRunLoop::main()) {
        run_loop.add_timer(Some(&timer), mode);
    }
}

define_class!(
    // SAFETY: NSObject puts no requirement on a subclass, and the class does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SucroseApplicationDelegate"]
    #[derive(Debug)]
    struct AppDelegate;

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for AppDelegate {}

    // SAFETY: both methods have the signatures AppKit declares for them.
    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate(&self, _sender: &NSApplication) -> NSApplicationTerminateReply {
            // A quit that is not the session's end is refused: the handler closes what it owns and then leaves the
            // loop. At a log out AppKit ends the process as soon as this returns, so it never holds the log out up. The
            // request comes from the run loop, so the handler gets the event at once; one that arrived in a run loop
            // nested inside the handler would only be queued, and the process would end without handling it.
            let since_notice = power_off_notice().map(|came| came.elapsed());
            let (event, now) = on_terminate(since_notice);
            deliver(event);
            if now {
                NSApplicationTerminateReply::TerminateNow
            } else {
                NSApplicationTerminateReply::TerminateCancel
            }
        }

        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn should_handle_reopen(&self, _sender: &NSApplication, _has_visible_windows: bool) -> bool {
            // The person opened the app while it runs. Which of Sucrose's processes macOS tells is its own choice
            // (06-PROBE.md, b_reopen_target), so the handler of each gets the event. No: there is nothing AppKit
            // should reopen by itself.
            deliver(LoopEvent::Reopen);
            false
        }
    }
);

impl AppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: -[NSObject init] takes no arguments and returns the initialised object.
        unsafe { msg_send![super(this), init] }
    }
}

/// The handler of SIGTERM does nothing: the signal only must not end the process, and the dispatch source below turns it
/// into an event. A caught signal is back at its default in a program this process starts, which an ignored one
/// (`SIG_IGN`) or a blocked one would not be: the renderers and the Portal stay endable.
extern "C" fn caught(_signal: libc::c_int) {}

/// The event handler of the SIGTERM source, on the main queue.
extern "C" fn terminate_asked(_context: *mut c_void) {
    deliver(LoopEvent::Quit);
}

/// SIGTERM (from launchd, a shutdown or `kill`) as [`LoopEvent::Quit`], while it lives.
#[derive(Debug)]
struct Termination {
    source: DispatchRetained<DispatchSource>,
    previous: libc::sighandler_t,
}

impl Termination {
    fn watch() -> Self {
        // The handler first, then the source: from here on the signal never ends the process.
        // SAFETY: `caught` only returns, so it is safe to run at any point of any thread.
        let previous = unsafe { libc::signal(libc::SIGTERM, caught as *const () as libc::sighandler_t) };
        // SAFETY: a signal source takes the signal number as its handle and no mask, and the type is libdispatch's own
        // constant, which is only pointed at.
        let source = unsafe {
            DispatchSource::new(
                (&raw const _dispatch_source_type_signal).cast_mut(),
                libc::SIGTERM as usize,
                0,
                Some(DispatchQueue::main()),
            )
        };
        source.set_event_handler_f(terminate_asked);
        source.activate();
        Self { source, previous }
    }
}

impl Drop for Termination {
    fn drop(&mut self) {
        self.source.cancel();
        if self.previous != libc::SIG_ERR {
            // SAFETY: `previous` is the disposition `signal` returned for this signal.
            unsafe { libc::signal(libc::SIGTERM, self.previous) };
        }
    }
}

fn cannot_start(message: &str) -> PlatformError {
    PlatformError::Failed {
        context: "event loop",
        message: message.to_owned(),
    }
}

/// The process main thread's NSApplication run loop. AppKit windows, notifications and the menu bar icon only work
/// while it runs, so the process that owns them runs it on its main thread.
#[derive(Debug)]
pub struct EventLoop {
    /// Also keeps the loop on the main thread: NSApplication is not `Send`.
    app: Retained<NSApplication>,
    /// The application's delegate, which NSApplication holds only weakly.
    _delegate: Retained<AppDelegate>,
    _display_changes: Observer,
    _power_off: Observer,
    /// Set by [`EventLoop::quit_on_termination`].
    termination: Option<Termination>,
    /// Set by [`EventLoop::register_raw_input`].
    mouse: RefCell<Option<MouseMonitors>>,
    /// Set by [`EventLoop::register_raw_input`], and only where macOS allows the keys.
    keys: RefCell<Option<KeyTap>>,
}

impl EventLoop {
    /// Sets the process up as an application with no Dock icon and no menu bar (06-CONTEXT D-31). Fails on any thread
    /// but the main one, and in a process that has no window server session (outside a graphical login).
    pub fn new() -> Result<Self, PlatformError> {
        let Some(mtm) = MainThreadMarker::new() else {
            return Err(cannot_start("AppKit runs only on the process main thread"));
        };
        if CGSessionCopyCurrentDictionary().is_none() {
            return Err(cannot_start(
                "no window server session: the process runs outside a GUI login session",
            ));
        }
        let app = autoreleasepool(|_| {
            let app = application::shared(mtm);
            // Inside a bundle whose Info.plist has LSUIElement the process is an accessory already, and setting the
            // policy it has answers false: the policy that holds afterwards says whether there is a Dock icon.
            if app.activationPolicy() != NSApplicationActivationPolicy::Accessory {
                app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
                if app.activationPolicy() != NSApplicationActivationPolicy::Accessory {
                    tracing::warn!("cannot make the process an accessory application, it may show a Dock icon");
                }
            }
            app.finishLaunching();
            app
        });
        let delegate = AppDelegate::new(mtm);
        app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        *power_off_notice() = None;
        // SAFETY: constants of AppKit that are never written.
        let (screens, power_off) = unsafe {
            (
                NSApplicationDidChangeScreenParametersNotification,
                NSWorkspaceWillPowerOffNotification,
            )
        };
        Ok(Self {
            app,
            _delegate: delegate,
            _display_changes: Observer::new(Center::Default, screens, || {
                input::forget_space();
                deliver(LoopEvent::DisplayChanged);
            }),
            // AppKit can ask applicationShouldTerminate: right after it posts this, in the same call, so the notice is
            // taken inside the post and not left to a queue.
            _power_off: Observer::on_posting_thread(Center::Workspace, power_off, || {
                *power_off_notice() = Some(Instant::now());
            }),
            termination: None,
            mouse: RefCell::new(None),
            keys: RefCell::new(None),
        })
    }

    /// From here on SIGTERM (from launchd or `kill`) does not end the process but arrives as [`LoopEvent::Quit`], for
    /// as long as the loop exists. The service asks for it, so that it closes its renderers first. A renderer does not:
    /// ended by SIGTERM it has to count as ended by a signal, which the service answers with a new one, and not as a
    /// clean exit, which it leaves alone.
    pub fn quit_on_termination(&mut self) {
        if self.termination.is_none() {
            self.termination = Some(Termination::watch());
        }
    }

    /// A handle for the timers of this loop ([`LoopTimers::set`] arrives as [`LoopEvent::Timer`] every `ms`
    /// milliseconds until [`LoopTimers::kill`]) that the handler can use while [`EventLoop::run`] owns the loop.
    pub fn timers(&self) -> LoopTimers {
        LoopTimers
    }

    /// A handle for the session and power notifications of this loop ([`LoopSignals::watch_session`],
    /// [`LoopSignals::watch_power`]) that the handler can use while [`EventLoop::run`] owns the loop.
    pub fn signals(&self) -> LoopSignals {
        LoopSignals
    }

    /// Reads the mouse and the keys for as long as the loop lives: what goes to other programs arrives as
    /// [`LoopEvent::Input`]. The mouse needs no permission (a global monitor of NSEvent). The keys come from an event tap
    /// that only listens, made while macOS says Input Monitoring is granted and else not at all: macOS is not asked here
    /// (D-11), and what it says is read again at the next call only. With `mouse` or `keyboard` false nothing reads that
    /// device (D-008), and a later call replaces what an earlier one made.
    ///
    /// # Errors
    /// [`PlatformError::Failed`] when macOS gives no monitor of the mouse. Without the keys the answer is Ok.
    pub fn register_raw_input(&self, mouse: bool, keyboard: bool) -> Result<(), PlatformError> {
        // The old monitor and tap go first, so that no event is heard twice.
        drop(self.mouse.take());
        drop(self.keys.take());
        if mouse {
            let monitors = MouseMonitors::new().ok_or_else(|| PlatformError::Failed {
                context: "raw input",
                message: "macOS gave no mouse monitor".to_owned(),
            })?;
            self.mouse.replace(Some(monitors));
        }
        if keyboard {
            match permission::state(Permission::InputMonitoring) {
                Some(PermissionState::Granted) => match KeyTap::new() {
                    Some(tap) => drop(self.keys.replace(Some(tap))),
                    None => tracing::warn!("macOS gave no event tap, the page gets no keyboard"),
                },
                // Not a warning: a person who did not allow the keys has no fault.
                answer => {
                    let state = match answer {
                        Some(PermissionState::Denied) => "denied",
                        _ => "not-asked",
                    };
                    tracing::info!(state, "keys are not read: macOS has not allowed Input Monitoring");
                }
            }
        }
        Ok(())
    }

    /// A handle that wakes or stops this loop from any thread, also before [`EventLoop::run`].
    pub fn proxy(&self) -> LoopProxy {
        LoopProxy
    }

    /// Runs the application and hands [`LoopEvent`]s to `handler` until it returns [`Flow::Exit`]
    /// ([`LoopEnd::Quit`]); [`LoopEnd::Failed`] when the run loop ended without that.
    pub fn run(self, handler: impl FnMut(LoopEvent) -> Flow) -> LoopEnd {
        /// Takes the handler out of the slot when `run` returns or unwinds.
        struct RemoveHandler;

        impl Drop for RemoveHandler {
            fn drop(&mut self) {
                drop(DELIVERY.with(Delivery::remove));
            }
        }

        let handler: Box<dyn FnMut(LoopEvent) -> Flow + '_> = Box::new(handler);
        // SAFETY: only the lifetime bound of the trait object changes, not its data or vtable. The box goes into the
        // slot of this thread, is called only while this function is on the stack, and `RemoveHandler` takes it out and
        // drops it before the function is left, so it never outlives what it borrows.
        let handler = unsafe { mem::transmute::<Box<dyn FnMut(LoopEvent) -> Flow + '_>, Handler>(handler) };
        let _remove = RemoveHandler;
        if DELIVERY.with(|delivery| delivery.install(handler)) == Flow::Continue {
            self.app.run();
        }
        if DELIVERY.with(Delivery::exited) {
            LoopEnd::Quit
        } else {
            tracing::error!("the application's run loop ended although nothing asked it to");
            LoopEnd::Failed
        }
    }
}

impl Drop for EventLoop {
    fn drop(&mut self) {
        self.app.setDelegate(None);
        session::release();
        // As on Windows, where they belong to the loop's window, the timers end with the loop.
        TIMERS.with_borrow_mut(|timers| timers.drain().for_each(|(_, timer)| timer.invalidate()));
    }
}

/// Runs `work` on the main thread: at once when this is the main thread, so a stopped timer is stopped when
/// [`LoopTimers::kill`] returns, else through the main dispatch queue.
fn on_main_thread(work: impl FnOnce() + Send + 'static) {
    if MainThreadMarker::new().is_some() {
        work();
    } else {
        DispatchQueue::main().exec_async(work);
    }
}

/// The callout of every loop timer; `info` is the timer id, not an address.
extern "C-unwind" fn timer_fired(_timer: *mut CFRunLoopTimer, info: *mut c_void) {
    fire(info.addr() as u32);
}

/// `extern "C"`: a panic of the handler ends the process here instead of unwinding through CoreFoundation, as it
/// does in a Windows window procedure.
extern "C" fn fire(id: u32) {
    deliver(LoopEvent::Timer(id));
}

fn start_timer(id: u32, ms: u32) {
    stop_timer(id);
    let interval = timer_seconds(ms);
    let mut context = CFRunLoopTimerContext {
        version: 0,
        info: ptr::without_provenance_mut(id as usize),
        retain: None,
        release: None,
        copyDescription: None,
    };
    // SAFETY: no allocator means the default one; the callout has the signature of CFRunLoopTimerCallBack and reads
    // `info` only as a number; the context is valid for the call, which copies it, and owns nothing to release.
    let timer = unsafe {
        CFRunLoopTimer::new(
            None,
            CFAbsoluteTimeGetCurrent() + interval,
            interval,
            0,
            0,
            Some(timer_fired),
            &mut context,
        )
    };
    let (Some(timer), Some(run_loop)) = (timer, CFRunLoop::main()) else {
        tracing::warn!(id, ms, "cannot start a loop timer");
        return;
    };
    // SAFETY: a constant of CoreFoundation, set before any code of the process runs and never written again.
    let modes = unsafe { kCFRunLoopCommonModes };
    run_loop.add_timer(Some(&timer), modes);
    TIMERS.with_borrow_mut(|timers| timers.insert(id, timer));
}

fn stop_timer(id: u32) {
    if let Some(timer) = TIMERS.with_borrow_mut(|timers| timers.remove(&id)) {
        timer.invalidate();
    }
    DELIVERY.with(|delivery| delivery.forget_timer(id));
}

/// Starts and stops the timers of an [`EventLoop`]. From another thread the change is made on the main thread a moment
/// later.
#[derive(Debug, Clone, Copy)]
pub struct LoopTimers;

impl LoopTimers {
    /// Starts (or restarts) the timer `id`; it keeps firing until [`LoopTimers::kill`].
    pub fn set(&self, id: u32, ms: u32) {
        on_main_thread(move || start_timer(id, ms));
    }

    /// Stops the timer `id`; stopping one that is not running does nothing.
    pub fn kill(&self, id: u32) {
        on_main_thread(move || stop_timer(id));
    }
}

/// Wakes or stops an [`EventLoop`] from any thread.
#[derive(Debug, Clone)]
pub struct LoopProxy;

impl LoopProxy {
    /// Makes the loop call its handler with [`LoopEvent::Wake`].
    pub fn wake(&self) {
        DispatchQueue::main().exec_async(|| deliver(LoopEvent::Wake));
    }

    /// Makes the loop call its handler with [`LoopEvent::Quit`].
    pub fn quit(&self) {
        DispatchQueue::main().exec_async(|| deliver(LoopEvent::Quit));
    }
}
