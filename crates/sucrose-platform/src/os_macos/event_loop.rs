//! The message loop on macOS: NSApplication's run loop on the process main thread, the only thread AppKit allows.
//!
//! The OS calls back without any reference to the loop, so the handler of [`EventLoop::run`] sits in a slot of the main
//! thread ([`Delivery`]). Timers are `CFRunLoopTimer`s of the main run loop. Wake and quit cross threads through the
//! main dispatch queue. That queue is serial and is not drained again while one of its blocks runs, so a run loop
//! nested inside the handler may see timers but no wake or quit before the outer call returns.

use std::{cell::RefCell, collections::HashMap, ffi::c_void, mem, ptr};

use dispatch2::DispatchQueue;
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_foundation::{
    CFAbsoluteTimeGetCurrent, CFRetained, CFRunLoop, CFRunLoopTimer, CFRunLoopTimerContext, kCFRunLoopCommonModes,
};
use objc2_core_graphics::CGSessionCopyCurrentDictionary;
use objc2_foundation::NSPoint;

use crate::{
    Flow, LoopEnd, LoopEvent, PlatformError,
    delivery::{Delivery, timer_seconds},
    unsupported::LoopSignals,
};

/// The handler of [`EventLoop::run`]; the lifetime of what it borrows is erased there.
type Handler = Box<dyn FnMut(LoopEvent) -> Flow>;

thread_local! {
    /// Only the main thread's copy is ever used.
    static DELIVERY: Delivery<Handler> = const { Delivery::new() };
    /// The running timers by id, on the main thread.
    static TIMERS: RefCell<HashMap<u32, CFRetained<CFRunLoopTimer>>> = RefCell::new(HashMap::new());
}

/// Hands `event` to the handler; only on the main thread.
fn deliver(event: LoopEvent) {
    if DELIVERY.with(|delivery| delivery.deliver(event)) == Flow::Exit {
        stop_application();
    }
}

/// Makes `-[NSApplication run]` return.
fn stop_application() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    app.stop(None);
    // `stop:` only sets a flag that `run` reads after it has handled an event. A timer or a dispatched block is no
    // event, so one that does nothing is posted to the front of the queue.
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
        Some(event) => app.postEvent_atStart(&event, true),
        None => tracing::error!("cannot make the event that ends the message loop"),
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
            let app = NSApplication::sharedApplication(mtm);
            if !app.setActivationPolicy(NSApplicationActivationPolicy::Accessory) {
                tracing::warn!("cannot make the process an accessory application, it may show a Dock icon");
            }
            app.finishLaunching();
            app
        });
        Ok(Self { app })
    }

    /// A handle for the timers of this loop ([`LoopTimers::set`] arrives as [`LoopEvent::Timer`] every `ms`
    /// milliseconds until [`LoopTimers::kill`]) that the handler can use while [`EventLoop::run`] owns the loop.
    pub fn timers(&self) -> LoopTimers {
        LoopTimers
    }

    /// A handle for the session and power notifications, which do not arrive on macOS yet.
    pub fn signals(&self) -> LoopSignals {
        LoopSignals
    }

    /// Always fails: nothing delivers raw input on macOS yet.
    pub fn register_raw_input(&self, _mouse: bool, _keyboard: bool) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported("raw input"))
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
