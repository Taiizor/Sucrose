//! The message loop of the thread that owns the desktop surface, and of the service's main thread.
//!
//! The loop owns a hidden top-level window (class `SucroseServiceWindow`). It is top-level rather than message-only
//! because `TaskbarCreated` and `WM_DISPLAYCHANGE` are only broadcast to top-level windows (later plans listen to them).
//!
//! `WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `WM_SETTINGCHANGE` and the broadcast `TaskbarCreated` are *sent* messages:
//! `GetMessageW` runs the window procedure for them and keeps waiting, so without another message nothing would hand
//! the queued event to the handler. The window procedure therefore posts a private `WM_DRAIN` after queuing one, which
//! makes `GetMessageW` return.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    ffi::c_void,
    marker::PhantomData,
    mem::size_of,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{ERROR_CLASS_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
            KillTimer, MSG, MSGFLT_ALLOW, MsgWaitForMultipleObjects, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND,
            PBT_APMSUSPEND, PM_REMOVE, PeekMessageW, PostMessageW, PostQuitMessage, QS_ALLINPUT, RegisterClassExW,
            RegisterWindowMessageW, SPI_SETWORKAREA, SetTimer, TranslateMessage, WM_APP, WM_DISPLAYCHANGE,
            WM_DPICHANGED, WM_ENDSESSION, WM_INPUT, WM_POWERBROADCAST, WM_QUIT, WM_SETTINGCHANGE, WM_TIMER,
            WM_WTSSESSION_CHANGE, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP, WTS_CONSOLE_CONNECT, WTS_CONSOLE_DISCONNECT,
            WTS_REMOTE_CONNECT, WTS_REMOTE_DISCONNECT, WTS_SESSION_LOCK, WTS_SESSION_LOGOFF, WTS_SESSION_LOGON,
            WTS_SESSION_UNLOCK,
        },
    },
    core::{HRESULT, PCWSTR, w},
};

use super::{os_error, raw_input, session};
use crate::{Flow, LoopEnd, LoopEvent, PlatformError, PowerEvent, SessionEvent};

/// Posted by [`LoopProxy::wake`].
const WM_WAKE: u32 = WM_APP;
/// Posted by [`LoopProxy::quit`].
const WM_QUIT_REQUEST: u32 = WM_APP + 1;
/// Posted by the window procedure itself after it queued an event from a sent message, so `GetMessageW` returns and
/// `run` drains `PENDING`. It carries no event.
const WM_DRAIN: u32 = WM_APP + 2;

const CLASS_NAME: PCWSTR = w!("SucroseServiceWindow");

/// The id Windows gave the registered `TaskbarCreated` message (0 until a loop exists). The shell broadcasts it to
/// every top-level window after explorer.exe started again.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

#[cfg(test)]
thread_local! {
    /// How many drain posts this thread made, so a test can see that a burst posts one.
    static DRAIN_POSTS: Cell<u32> = const { Cell::new(0) };
}

thread_local! {
    /// Whether a `WM_DRAIN` is already posted and not yet dispatched on this thread, so a burst of sent messages
    /// posts one, not one per message (T-02-35).
    static DRAIN_POSTED: Cell<bool> = const { Cell::new(false) };
}

thread_local! {
    /// Events the window procedure received on this thread, waiting for `run` to hand them to the handler. A
    /// window procedure can also run inside another modal loop (an open tray menu), so it only queues. Display and
    /// shell messages are sent, not posted: `GetMessageW` does not return for them, which is why `WM_DRAIN` exists.
    static PENDING: RefCell<VecDeque<LoopEvent>> = const { RefCell::new(VecDeque::new()) };
}

/// The session event a `WM_WTSSESSION_CHANGE` code (its `wParam`) stands for; the codes this crate does not use give `None`.
fn session_event(code: u32) -> Option<SessionEvent> {
    match code {
        WTS_CONSOLE_CONNECT => Some(SessionEvent::ConsoleConnected),
        WTS_CONSOLE_DISCONNECT => Some(SessionEvent::ConsoleDisconnected),
        WTS_REMOTE_CONNECT => Some(SessionEvent::RemoteConnected),
        WTS_REMOTE_DISCONNECT => Some(SessionEvent::RemoteDisconnected),
        WTS_SESSION_LOGON => Some(SessionEvent::LoggedOn),
        WTS_SESSION_LOGOFF => Some(SessionEvent::LoggedOff),
        WTS_SESSION_LOCK => Some(SessionEvent::Locked),
        WTS_SESSION_UNLOCK => Some(SessionEvent::Unlocked),
        _ => None,
    }
}

/// The power event a `WM_POWERBROADCAST` code (its `wParam`) stands for. A resume is announced twice on most PCs
/// (automatic and by the user); both mean the PC is awake, and the receiver treats a repeat as no change.
fn power_event(code: u32) -> Option<PowerEvent> {
    match code {
        PBT_APMSUSPEND => Some(PowerEvent::Suspend),
        PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => Some(PowerEvent::Resume),
        _ => None,
    }
}

/// Makes `GetMessageW` return so `run` hands the queued events to the handler, unless a drain is already on its way.
fn request_drain(hwnd: HWND) {
    if DRAIN_POSTED.get() {
        return;
    }
    DRAIN_POSTED.set(true);
    // SAFETY: plain handle and integers; PostMessageW validates the handle. It is called from the thread that owns
    // the window, from inside its window procedure, which is allowed.
    match unsafe { PostMessageW(Some(hwnd), WM_DRAIN, WPARAM(0), LPARAM(0)) } {
        Ok(()) => {
            #[cfg(test)]
            DRAIN_POSTS.with(|posts| posts.set(posts.get() + 1));
        }
        Err(error) => {
            // The next event tries again.
            DRAIN_POSTED.set(false);
            tracing::debug!(%error, "cannot post the drain message to the loop window");
        }
    }
}

unsafe extern "system" fn loop_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_INPUT {
        // Posted, not sent: `GetMessageW` returns for it and `run` drains right after. Only a window that registered for
        // raw input (see [`EventLoop::register_raw_input`]) ever gets this message.
        raw_input::decode(lparam, |event| {
            PENDING.with(|pending| pending.borrow_mut().push_back(LoopEvent::Input(event)));
        });
        // SAFETY: forwards the arguments the OS gave this window procedure, unchanged; background raw input needs the
        // default procedure to clean the record up.
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    }
    if message == WM_POWERBROADCAST {
        // Answering TRUE is how a window accepts the notification. Only a suspend or resume is of interest; the queue
        // is drained after the (sent) message so the handler runs before the PC sleeps.
        if let Some(event) = power_event(wparam.0 as u32) {
            PENDING.with(|pending| pending.borrow_mut().push_back(LoopEvent::Power(event)));
            request_drain(hwnd);
        }
        return LRESULT(1);
    }
    let taskbar_created = TASKBAR_CREATED.load(Ordering::Relaxed);
    // The second field says whether the message was sent (not posted) and so needs a drain post to be noticed.
    let event = match message {
        WM_WAKE => Some((LoopEvent::Wake, false)),
        WM_QUIT_REQUEST => Some((LoopEvent::Quit, false)),
        WM_DISPLAYCHANGE | WM_DPICHANGED => Some((LoopEvent::DisplayChanged, true)),
        // Only a change of the work area matters here; every other setting goes to the default procedure.
        WM_SETTINGCHANGE if wparam.0 == SPI_SETWORKAREA.0 as usize => Some((LoopEvent::DisplayChanged, true)),
        WM_TIMER => Some((LoopEvent::Timer(wparam.0 as u32), false)),
        WM_WTSSESSION_CHANGE => session_event(wparam.0 as u32).map(|event| (LoopEvent::Session(event), true)),
        // `wParam` is nonzero when the session really ends (zero: a shutdown that was cancelled). The queue is drained after this
        // sent message, so the handler runs before the OS ends the process.
        WM_ENDSESSION if wparam.0 != 0 => Some((LoopEvent::EndSession, true)),
        _ if taskbar_created != 0 && message == taskbar_created => Some((LoopEvent::ShellRestarted, true)),
        _ => None,
    };
    if let Some((event, sent)) = event {
        PENDING.with(|pending| pending.borrow_mut().push_back(event));
        if sent {
            request_drain(hwnd);
        }
        return LRESULT(0);
    }
    if message == WM_DRAIN {
        // No event of its own: `GetMessageW` returning for it is the point. `run` drains right after dispatching it,
        // also when a modal loop (the tray menu) dispatched it, because the drain happens once that dispatch returns.
        DRAIN_POSTED.set(false);
        return LRESULT(0);
    }
    // SAFETY: forwards the arguments the OS gave this window procedure, unchanged.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn create_window() -> Result<HWND, PlatformError> {
    // SAFETY: a null module name returns the handle of this executable.
    let module = unsafe { GetModuleHandleW(None) }.map_err(|e| os_error("GetModuleHandleW", &e))?;
    let instance = HINSTANCE(module.0);
    let class = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(loop_proc),
        hInstance: instance,
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };
    // SAFETY: `class` is fully initialized and its strings and procedure live for the whole process.
    if unsafe { RegisterClassExW(&class) } == 0 {
        // SAFETY: reads the calling thread's last error.
        let code = unsafe { GetLastError() };
        if code != ERROR_CLASS_ALREADY_EXISTS {
            return Err(PlatformError::Os {
                context: "RegisterClassExW",
                code: HRESULT::from_win32(code.0).0,
            });
        }
    }
    // SAFETY: the class is registered above and the strings are valid; no parent, menu or creation data is passed.
    // The window is never shown: it only receives messages.
    unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS_NAME,
            w!("Sucrose service"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
    .map_err(|e| os_error("CreateWindowExW", &e))
}

/// Waits up to `duration` while this thread keeps dispatching its messages, so the windows it owns (the loop window
/// and a desktop surface) stay responsive and a sent message from another thread is not left waiting. A `WM_QUIT`
/// found in the queue ends the wait early and is posted again for the loop that runs later; `true` then. `false`
/// when the whole time passed.
pub(super) fn wait_pumping(duration: Duration) -> bool {
    let deadline = Instant::now() + duration;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return false;
        }
        let millis = u32::try_from(remaining.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: no handle is waited for (an empty list is allowed); the call returns when a message arrives or the
        // time is up, and only reads this thread's own queue state.
        let _ = unsafe { MsgWaitForMultipleObjects(None, false, millis, QS_ALLINPUT) };
        if dispatch_waiting() {
            return true;
        }
    }
}

/// Dispatches every message in this thread's queue without blocking; `true` when it found `WM_QUIT`, which it posts
/// again.
fn dispatch_waiting() -> bool {
    let mut message = MSG::default();
    // SAFETY: `message` is a valid out pointer; a null window handle takes the messages of every window of this
    // thread, and PM_REMOVE takes each one out of the queue.
    while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
        if message.message == WM_QUIT {
            // SAFETY: plain integer; it only posts WM_QUIT to this thread's queue, so a later loop still sees it.
            unsafe { PostQuitMessage(message.wParam.0 as i32) };
            return true;
        }
        // SAFETY: `message` was filled by PeekMessageW just above.
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    false
}

/// Hands the queued events to `handler`, one at a time so that it may cause more events; `false` once it asked to exit.
fn drain_pending(handler: &mut impl FnMut(LoopEvent) -> Flow) -> bool {
    while let Some(event) = PENDING.with(|pending| pending.borrow_mut().pop_front()) {
        if handler(event) == Flow::Exit {
            return false;
        }
    }
    true
}

/// The thread's `GetMessageW` loop. A child window of another process (the desktop surface, an embedded player)
/// and a tray icon only work while the thread that created them pumps messages, so this must run on that thread.
#[derive(Debug)]
pub struct EventLoop {
    hwnd: HWND,
    /// The loop belongs to the thread that created it.
    _thread_bound: PhantomData<*const ()>,
}

/// Registers `TaskbarCreated` and lets it through the message filter of an elevated process, so the loop also hears
/// a shell restart when this process runs with higher rights than explorer.exe.
fn register_shell_messages(hwnd: HWND) {
    // SAFETY: the string is a valid NUL-terminated literal; the call only registers a message name.
    let message = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    if message == 0 {
        tracing::warn!("cannot register the TaskbarCreated message, a shell restart will not be noticed");
        return;
    }
    TASKBAR_CREATED.store(message, Ordering::Relaxed);
    // SAFETY: `hwnd` is the window this thread just created; no CHANGEFILTERSTRUCT is requested back.
    if let Err(error) = unsafe { ChangeWindowMessageFilterEx(hwnd, message, MSGFLT_ALLOW, None) } {
        tracing::debug!(%error, "cannot allow TaskbarCreated through the message filter");
    }
}

impl EventLoop {
    /// Creates the loop's window on the calling thread, which also creates the thread's message queue.
    pub fn new() -> Result<Self, PlatformError> {
        let hwnd = create_window()?;
        register_shell_messages(hwnd);
        Ok(Self {
            hwnd,
            _thread_bound: PhantomData,
        })
    }

    /// A handle for the timers of this loop ([`LoopTimers::set`] arrives as [`LoopEvent::Timer`] every `ms`
    /// milliseconds until [`LoopTimers::kill`]) that the handler can use while [`EventLoop::run`] owns the loop.
    pub fn timers(&self) -> LoopTimers {
        LoopTimers { hwnd: self.hwnd }
    }

    /// A handle for the session and power notifications of this loop ([`LoopSignals::watch_session`],
    /// [`LoopSignals::watch_power`]) that the handler can use while [`EventLoop::run`] owns the loop.
    pub fn signals(&self) -> LoopSignals {
        LoopSignals { hwnd: self.hwnd }
    }

    /// Registers this loop's window for raw input, also while another window is in front (`RIDEV_INPUTSINK`): the
    /// mouse when `mouse` is set, the keyboard when `keyboard` is set. What arrives is handed to the handler as
    /// [`LoopEvent::Input`]. Nothing is registered, and no cost paid, when neither is set.
    pub fn register_raw_input(&self, mouse: bool, keyboard: bool) -> Result<(), PlatformError> {
        raw_input::register(self.hwnd, mouse, keyboard)
    }

    /// Does nothing: Windows asks a program to end with window messages, which the loop's window gets already.
    pub fn quit_on_termination(&mut self) {}

    /// A handle that wakes or stops this loop from any thread.
    pub fn proxy(&self) -> LoopProxy {
        LoopProxy {
            hwnd: self.hwnd.0 as isize,
        }
    }

    /// Dispatches messages and hands [`LoopEvent`]s to `handler` until it returns [`Flow::Exit`] or the thread is
    /// told to quit ([`LoopEnd::Quit`]); [`LoopEnd::Failed`] when the OS cannot hand out messages any more.
    pub fn run(self, mut handler: impl FnMut(LoopEvent) -> Flow) -> LoopEnd {
        let mut message = MSG::default();
        loop {
            // Events queued while this thread dispatched messages outside the loop (see [`wait_pumping`]) are
            // handled before it blocks, not only after the next message.
            if !drain_pending(&mut handler) {
                return LoopEnd::Quit;
            }
            // SAFETY: `message` is a valid out pointer; a null window handle takes the messages of every window of
            // this thread.
            let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
            match result.0 {
                0 => return LoopEnd::Quit,
                -1 => {
                    tracing::error!("GetMessageW failed, the message loop ends");
                    return LoopEnd::Failed;
                }
                _ => {
                    // SAFETY: `message` was filled by GetMessageW just above.
                    unsafe {
                        let _ = TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
            }
            if !drain_pending(&mut handler) {
                return LoopEnd::Quit;
            }
        }
    }
}

impl Drop for EventLoop {
    fn drop(&mut self) {
        session::release(self.hwnd);
        // SAFETY: the window was created by this thread (the loop is not Send) and is destroyed exactly once, here.
        // A failure leaves nothing to act on at shutdown.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Starts and stops the timers of an [`EventLoop`]. It belongs to the loop's thread (a window timer can only be
/// changed by the thread that owns the window), which `HWND` not being `Send` already enforces.
#[derive(Debug, Clone, Copy)]
pub struct LoopTimers {
    hwnd: HWND,
}

impl LoopTimers {
    /// Starts (or restarts) the timer `id`; it keeps firing until [`LoopTimers::kill`].
    pub fn set(&self, id: u32, ms: u32) {
        // SAFETY: the window belongs to the calling thread (see the type); a null callback makes the timer post
        // WM_TIMER to the window. Setting an existing id replaces that timer.
        if unsafe { SetTimer(Some(self.hwnd), id as usize, ms, None) } == 0 {
            tracing::warn!(id, ms, "cannot start a loop timer");
        }
    }

    /// Stops the timer `id`; stopping one that is not running does nothing.
    pub fn kill(&self, id: u32) {
        // SAFETY: the window belongs to the calling thread; an unknown timer id only makes the call fail.
        if let Err(error) = unsafe { KillTimer(Some(self.hwnd), id as usize) } {
            tracing::trace!(id, %error, "no such loop timer to stop");
        }
    }
}

/// Starts and stops the session and power notifications of an [`EventLoop`]. Nothing is registered until it is asked
/// for (D-008): a rule that is not armed costs no notification. Like [`LoopTimers`] it belongs to the loop's thread.
#[derive(Debug, Clone, Copy)]
pub struct LoopSignals {
    hwnd: HWND,
}

impl LoopSignals {
    /// Starts or stops the [`LoopEvent::Session`] events (lock, user switch, log off, remote connect) of this
    /// session. `true` when the state asked for holds, `false` when the OS refused the registration.
    pub fn watch_session(&self, on: bool) -> bool {
        session::watch_session(self.hwnd, on)
    }

    /// Starts or stops the [`LoopEvent::Power`] events (suspend and resume), which also arrive on Modern Standby
    /// machines. `true` when the state asked for holds, `false` when the OS refused the registration.
    pub fn watch_power(&self, on: bool) -> bool {
        session::watch_power(self.hwnd, on)
    }

    /// Registers nothing: `false`, Windows posts no [`LoopEvent::SpaceChanged`].
    pub fn watch_spaces(&self, _on: bool) -> bool {
        false
    }
}

/// Wakes or stops an [`EventLoop`] from any thread.
#[derive(Debug, Clone)]
pub struct LoopProxy {
    /// The loop window's handle. A window handle is only an identifier the OS validates on every call, so it may be
    /// used from any thread; it is kept as an integer because `HWND` itself is not `Send`.
    hwnd: isize,
}

impl LoopProxy {
    /// Makes the loop call its handler with [`LoopEvent::Wake`].
    pub fn wake(&self) {
        self.post(WM_WAKE);
    }

    /// Makes the loop call its handler with [`LoopEvent::Quit`].
    pub fn quit(&self) {
        self.post(WM_QUIT_REQUEST);
    }

    fn post(&self, message: u32) {
        let hwnd = HWND(self.hwnd as *mut c_void);
        // SAFETY: plain handle and integers; PostMessageW validates the handle and may be called from any thread. It
        // fails (and is logged) once the loop's window is gone.
        if let Err(error) = unsafe { PostMessageW(Some(hwnd), message, WPARAM(0), LPARAM(0)) } {
            tracing::debug!(%error, "cannot post a message to the loop window");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{Arc, Mutex},
        thread,
        time::{Duration, Instant},
    };

    use windows::Win32::UI::WindowsAndMessaging::{SMTO_NORMAL, SendMessageTimeoutW, SendMessageW, SendNotifyMessageW};

    use super::*;

    /// How long the sender waits so the loop is already inside GetMessageW with an empty queue.
    const SEND_AFTER: Duration = Duration::from_millis(100);
    /// A broken loop only ends through this quit, so a regression fails instead of hanging the run.
    const WATCHDOG: Duration = Duration::from_secs(3);
    /// A sent message must reach the handler well before the watchdog.
    const LIMIT: Duration = Duration::from_millis(500);

    /// Runs a loop on this thread, lets another thread call `send` with the loop window's handle after
    /// [`SEND_AFTER`], and returns when the send started and every event the handler saw (with its arrival time) up
    /// to the first one that satisfies `done`. Sent messages are never posted: a posted message wakes GetMessageW
    /// and hides the bug these tests guard against.
    fn run_after_send(
        done: impl Fn(&LoopEvent) -> bool,
        send: impl FnOnce(isize) + Send + 'static,
    ) -> (Instant, Vec<(Instant, LoopEvent)>) {
        let event_loop = EventLoop::new().expect("the loop window can be created");
        let proxy = event_loop.proxy();
        let hwnd = proxy.hwnd;
        let sent_at = Arc::new(Mutex::new(None));
        let sender_clock = Arc::clone(&sent_at);
        let sender = thread::spawn(move || {
            thread::sleep(SEND_AFTER);
            *sender_clock.lock().expect("the clock is not poisoned") = Some(Instant::now());
            send(hwnd);
        });
        let watchdog = thread::spawn(move || {
            thread::sleep(WATCHDOG);
            proxy.quit();
        });
        let mut seen = Vec::new();
        event_loop.run(|event| {
            seen.push((Instant::now(), event));
            if done(&event) || event == LoopEvent::Quit {
                Flow::Exit
            } else {
                Flow::Continue
            }
        });
        sender.join().expect("the sender thread ends");
        drop(watchdog);
        let started = sent_at
            .lock()
            .expect("the clock is not poisoned")
            .expect("the sender recorded its start");
        (started, seen)
    }

    fn assert_arrived_at_once(expected: LoopEvent, started: Instant, seen: &[(Instant, LoopEvent)]) {
        let (arrived, first) = seen.first().expect("the handler saw an event");
        assert_eq!(
            *first, expected,
            "the first event is the sent one, not the watchdog quit"
        );
        let delay = arrived.duration_since(started);
        assert!(delay < LIMIT, "the event took {delay:?} to reach the handler");
    }

    #[test]
    fn waiting_dispatches_a_posted_message_and_still_waits_the_whole_time() {
        let event_loop = EventLoop::new().expect("the loop window can be created");
        let proxy = event_loop.proxy();
        let sender = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            proxy.wake();
        });
        let started = Instant::now();

        let quit = wait_pumping(Duration::from_millis(300));

        sender.join().expect("the sender thread ends");
        assert!(!quit, "no WM_QUIT was posted");
        assert!(
            started.elapsed() >= Duration::from_millis(290),
            "the wait was cut short"
        );
        let queued: Vec<LoopEvent> = PENDING.with(|pending| pending.borrow_mut().drain(..).collect());
        assert_eq!(
            queued,
            vec![LoopEvent::Wake],
            "the posted message reached the window procedure"
        );
    }

    #[test]
    fn waiting_ends_at_a_quit_message_and_posts_it_again() {
        // SAFETY: plain integer; posts WM_QUIT to this thread's queue.
        unsafe { PostQuitMessage(7) };

        let started = Instant::now();
        let quit = wait_pumping(Duration::from_secs(5));

        assert!(quit, "the quit message was seen");
        assert!(started.elapsed() < Duration::from_secs(2), "the wait ended early");
        let mut message = MSG::default();
        // SAFETY: `message` is a valid out pointer; WM_QUIT is only ever retrieved with a null window.
        let again = unsafe { PeekMessageW(&mut message, None, WM_QUIT, WM_QUIT, PM_REMOVE) };
        assert!(again.as_bool(), "the quit message was posted again");
        assert_eq!(message.wParam.0, 7, "with its exit code");
    }

    #[test]
    fn sent_display_change_reaches_the_handler_without_a_post() {
        let (started, seen) = run_after_send(
            |event| *event == LoopEvent::DisplayChanged,
            |hwnd| {
                // SAFETY: a plain handle and integers; the call validates the handle and does not wait for the loop.
                let _ =
                    unsafe { SendNotifyMessageW(HWND(hwnd as *mut c_void), WM_DISPLAYCHANGE, WPARAM(0), LPARAM(0)) };
            },
        );
        assert_arrived_at_once(LoopEvent::DisplayChanged, started, &seen);
    }

    #[test]
    fn sent_work_area_change_reaches_the_handler_without_a_post() {
        let (started, seen) = run_after_send(
            |event| *event == LoopEvent::DisplayChanged,
            |hwnd| {
                // SAFETY: a plain handle and integers; the 1 s timeout keeps a broken loop from blocking this thread.
                let _ = unsafe {
                    SendMessageTimeoutW(
                        HWND(hwnd as *mut c_void),
                        WM_SETTINGCHANGE,
                        WPARAM(SPI_SETWORKAREA.0 as usize),
                        LPARAM(0),
                        SMTO_NORMAL,
                        1000,
                        None,
                    )
                };
            },
        );
        assert_arrived_at_once(LoopEvent::DisplayChanged, started, &seen);
    }

    #[test]
    fn sent_taskbar_created_reaches_the_handler_without_a_post() {
        let (started, seen) = run_after_send(
            |event| *event == LoopEvent::ShellRestarted,
            |hwnd| {
                let message = TASKBAR_CREATED.load(Ordering::Relaxed);
                // SAFETY: a plain handle and integers; the call validates the handle and does not wait for the loop.
                let _ = unsafe { SendNotifyMessageW(HWND(hwnd as *mut c_void), message, WPARAM(0), LPARAM(0)) };
            },
        );
        assert_arrived_at_once(LoopEvent::ShellRestarted, started, &seen);
    }

    /// Posts the session change codes to the loop window and returns the session events the handler saw, in order.
    /// This is also how Log Out is proven without ending the session: the same message Windows sends for it.
    fn session_events_after_posting(codes: &'static [u32]) -> Vec<SessionEvent> {
        let seen = Cell::new(0_usize);
        let (_, events) = run_after_send(
            |event| {
                if matches!(event, LoopEvent::Session(_)) {
                    seen.set(seen.get() + 1);
                }
                seen.get() == codes.len()
            },
            move |hwnd| {
                for code in codes {
                    // SAFETY: a plain handle and integers; PostMessageW validates the handle.
                    let _ = unsafe {
                        PostMessageW(
                            Some(HWND(hwnd as *mut c_void)),
                            WM_WTSSESSION_CHANGE,
                            WPARAM(*code as usize),
                            LPARAM(1),
                        )
                    };
                }
            },
        );
        events
            .into_iter()
            .filter_map(|(_, event)| match event {
                LoopEvent::Session(event) => Some(event),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_posted_session_change_arrives_as_the_session_event_in_order() {
        let events = session_events_after_posting(&[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(
            events,
            vec![
                SessionEvent::ConsoleConnected,
                SessionEvent::ConsoleDisconnected,
                SessionEvent::RemoteConnected,
                SessionEvent::RemoteDisconnected,
                SessionEvent::LoggedOn,
                SessionEvent::LoggedOff,
                SessionEvent::Locked,
                SessionEvent::Unlocked,
            ]
        );
    }

    #[test]
    fn a_posted_end_of_session_arrives_as_the_end_session_event_and_a_cancelled_one_does_not() {
        let seen = Cell::new(0_usize);
        let (_, events) = run_after_send(
            |event| {
                if matches!(event, LoopEvent::EndSession) {
                    seen.set(seen.get() + 1);
                }
                seen.get() == 1
            },
            |hwnd| {
                for ending in [0_usize, 1] {
                    // SAFETY: a plain handle and integers; PostMessageW validates the handle. The message goes to the hidden loop
                    // window of this test only: no session ends.
                    let _ = unsafe {
                        PostMessageW(
                            Some(HWND(hwnd as *mut c_void)),
                            WM_ENDSESSION,
                            WPARAM(ending),
                            LPARAM(0),
                        )
                    };
                }
            },
        );
        let ends = events
            .iter()
            .filter(|(_, event)| matches!(event, LoopEvent::EndSession))
            .count();
        assert_eq!(ends, 1, "only the end that was not cancelled is an event");
    }

    #[test]
    fn a_session_change_code_the_rules_do_not_use_is_ignored() {
        assert_eq!(session_event(9), None, "remote control");
        assert_eq!(session_event(0), None);
        assert_eq!(session_event(10), None, "session create");
    }

    #[test]
    fn a_posted_power_broadcast_arrives_as_suspend_or_resume() {
        let seen = Cell::new(0_usize);
        let (_, events) = run_after_send(
            |event| {
                if matches!(event, LoopEvent::Power(_)) {
                    seen.set(seen.get() + 1);
                }
                seen.get() == 3
            },
            |hwnd| {
                for code in [
                    PBT_APMSUSPEND,
                    PBT_APMRESUMEAUTOMATIC,
                    PBT_APMRESUMESUSPEND,
                    10, /* status change */
                ] {
                    // SAFETY: a plain handle and integers; PostMessageW validates the handle.
                    let _ = unsafe {
                        PostMessageW(
                            Some(HWND(hwnd as *mut c_void)),
                            WM_POWERBROADCAST,
                            WPARAM(code as usize),
                            LPARAM(0),
                        )
                    };
                }
            },
        );
        let power: Vec<PowerEvent> = events
            .into_iter()
            .filter_map(|(_, event)| match event {
                LoopEvent::Power(event) => Some(event),
                _ => None,
            })
            .collect();
        assert_eq!(power, vec![PowerEvent::Suspend, PowerEvent::Resume, PowerEvent::Resume]);
    }

    #[test]
    fn the_session_and_power_registrations_can_be_switched_on_and_off_again() {
        let event_loop = EventLoop::new().expect("the loop window can be created");
        let signals = event_loop.signals();
        assert!(signals.watch_session(true));
        assert!(signals.watch_session(true), "a second request changes nothing");
        assert!(signals.watch_session(false));
        assert!(signals.watch_power(true));
        assert!(signals.watch_power(true), "a second request changes nothing");
        assert!(signals.watch_power(false));
        assert!(signals.watch_power(false), "stopping what is stopped is fine");
    }

    #[test]
    fn sent_burst_is_delivered_in_full_with_one_drain_post() {
        let event_loop = EventLoop::new().expect("the loop window can be created");
        let hwnd = event_loop.hwnd;
        DRAIN_POSTS.with(|posts| posts.set(0));
        for _ in 0..20 {
            // SAFETY: the window belongs to this thread, so the message goes straight to its procedure.
            unsafe { SendMessageW(hwnd, WM_DISPLAYCHANGE, Some(WPARAM(0)), Some(LPARAM(0))) };
        }
        assert_eq!(
            DRAIN_POSTS.with(Cell::get),
            1,
            "a burst posts one drain, not one per message"
        );
        let proxy = event_loop.proxy();
        let watchdog = thread::spawn(move || {
            thread::sleep(WATCHDOG);
            proxy.quit();
        });
        let mut changes = 0;
        event_loop.run(|event| {
            if event == LoopEvent::DisplayChanged {
                changes += 1;
            }
            if changes == 20 || event == LoopEvent::Quit {
                Flow::Exit
            } else {
                Flow::Continue
            }
        });
        drop(watchdog);
        assert_eq!(changes, 20, "every sent message becomes one event");
    }
}
