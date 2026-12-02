//! Starting an Application wallpaper's exe and embedding its real main window in the desktop surface (TYPE-06, D-28, D-29).
//!
//! The exe starts in a kill-on-close job of its own, so the program and everything it starts end when the renderer ends for
//! any reason. Its window is found through window events (and one scan of the open windows), only among the windows of
//! the started process tree, and is never taken from a process handle (the legacy passed one as a window handle). Messages
//! to the program's windows never block this thread for long: positions are queued (`SWP_ASYNCWINDOWPOS`) and answers are
//! asked for with a timeout, because a window parented across processes shares its input queue with the surface's thread
//! (T-04-168).

use std::{
    cell::RefCell,
    collections::HashSet,
    ffi::c_void,
    os::windows::{
        io::{AsHandle, AsRawHandle},
        process::CommandExt,
    },
    path::Path,
    process::{Child, Command},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM, POINT, RECT, WPARAM},
        Graphics::Gdi::ClientToScreen,
        System::Threading::{INFINITE, WaitForSingleObject},
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            WindowsAndMessaging::{
                BM_CLICK, EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW,
                EnumWindows, FindWindowExW, GA_PARENT, GW_CHILD, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor,
                GetClassNameW, GetClientRect, GetDesktopWindow, GetWindow, GetWindowLongPtrW, GetWindowRect,
                GetWindowThreadProcessId, IsWindow, IsWindowVisible, OBJID_WINDOW, PostMessageW, SMTO_ABORTIFHUNG,
                SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
                SWP_NOZORDER, SWP_SHOWWINDOW, SendMessageTimeoutW, SetParent, SetWindowLongPtrW, SetWindowPos,
                WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_NULL,
            },
        },
    },
    core::{BOOL, w},
};

use super::{RendererJob, audio_session::process_parents, event_loop::wait_pumping, os_error};
use crate::{
    PlatformError,
    app::{
        AppWindow, AppWindowError, Choice, CorrectionBudget, WatchEvent, WindowCandidate, choose, embedded_ex_style,
        embedded_style, input_messages, input_targets,
    },
    audio::descendants,
    input::InputEvent,
};

/// How often the wait for a window looks again between messages.
const LOOK_EVERY: Duration = Duration::from_millis(40);
/// How long a window of the program may take to answer a message before it counts as hung.
const ANSWER_WITHIN_MS: u32 = 1000;
/// The most window handles the hook remembers while it waits: windows of every program are announced to it.
const MAX_NOTED: usize = 4096;

thread_local! {
    /// The windows the hook heard of, oldest first, by handle.
    static NOTED: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
    /// What the location watch of this thread's embedded window needs inside its WinEvent callback. One renderer embeds
    /// one program's window, so there is one.
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
}

/// The state the location watch shares with its callback.
struct Watch {
    /// The embedded window, 0 while there is none (it was destroyed and the next one is awaited).
    window: isize,
    /// The surface the window is embedded in.
    surface: isize,
    /// The surface's rectangle on the virtual screen, for its size when the client area cannot be read.
    rect: [i32; 4],
    /// How often the window was put back lately; it outlives a window the program made anew.
    budget: CorrectionBudget,
    /// The corrections are used up: the window keeps moving and is left alone from now on.
    fighting: bool,
    /// The embedded window was destroyed since the last [`AppProcess::take_watch_event`].
    destroyed: bool,
    /// Wakes the renderer's message loop when something needs its attention.
    wake: Arc<dyn Fn() + Send + Sync>,
}

/// A program started as an Application wallpaper, with the job that ends it.
#[derive(Debug)]
pub struct AppProcess {
    /// Ends the program's whole tree when it closes.
    job: RendererJob,
    child: Child,
    /// The window event hook that hears of new windows while one is awaited.
    hook: Option<HWINEVENTHOOK>,
    /// The hooks that watch the embedded window's location and destruction.
    watch_hooks: Vec<HWINEVENTHOOK>,
    /// Set once the started process has ended, by the thread that waits for it.
    exited: Option<Arc<AtomicBool>>,
}

impl AppProcess {
    /// Starts `exe` with `tail` as the rest of its command line (see [`crate::app::argument_tail`]) and `working_dir` as
    /// its current folder, in a kill-on-close job of its own. The exe is started directly: no shell, no elevation (a
    /// program that needs one does not start and the error says so). The window hook is installed first, so a window
    /// the program shows at once is not missed.
    ///
    /// # Errors
    /// When the job cannot be made or the program cannot be started.
    pub fn start(exe: &Path, tail: Option<&str>, working_dir: &Path) -> Result<Self, PlatformError> {
        let job = RendererJob::new()?;
        NOTED.with(|noted| noted.borrow_mut().clear());
        let hook = note_hook();
        let mut command = Command::new(exe);
        command.current_dir(working_dir);
        if let Some(tail) = tail {
            command.raw_arg(tail);
        }
        let child = match job.spawn(&mut command) {
            Ok(child) => child,
            Err(error) => {
                if let Some(hook) = hook {
                    // SAFETY: `hook` came from the successful SetWinEventHook above and is removed once.
                    let _ = unsafe { UnhookWinEvent(hook) };
                }
                return Err(PlatformError::Failed {
                    context: "start the application",
                    message: error.to_string(),
                });
            }
        };
        Ok(Self {
            job,
            child,
            hook,
            watch_hooks: Vec::new(),
            exited: None,
        })
    }

    /// The process id the program was started as.
    #[must_use]
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Waits up to `timeout` for a window of the program's process tree to embed, dispatching this thread's messages
    /// meanwhile (the window events arrive through them, and the surface this thread owns stays responsive). Which window
    /// wins is [`choose`]'s decision; a `Play!` button it names is clicked once with a message to that button.
    ///
    /// # Errors
    /// [`AppWindowError::Timeout`] when no window shows in time, [`AppWindowError::Exited`] when the program and every
    /// process it started ended first.
    pub fn wait_for_window(&mut self, timeout: Duration) -> Result<AppWindow, AppWindowError> {
        // The hook of `start` is gone after the first wait; a later wait (the program made its window anew) hears again.
        if self.hook.is_none() {
            NOTED.with(|noted| noted.borrow_mut().clear());
            self.hook = note_hook();
        }
        let result = self.look_for_window(timeout);
        self.finish_waiting();
        result
    }

    fn look_for_window(&mut self, timeout: Duration) -> Result<AppWindow, AppWindowError> {
        let deadline = Instant::now() + timeout;
        let root = self.child.id();
        // Windows in the order they were first seen as candidates.
        let mut order: Vec<isize> = Vec::new();
        let mut clicked: HashSet<isize> = HashSet::new();
        let mut first_seen: Option<Instant> = None;
        loop {
            let tree = process_tree(root)?;
            for handle in noted_windows().into_iter().chain(top_level_windows()) {
                if !order.contains(&handle)
                    && !clicked.contains(&handle)
                    && owner_pid(handle).is_some_and(|pid| tree.contains(&pid))
                {
                    order.push(handle);
                }
            }
            order.retain(|handle| is_alive(*handle));
            let candidates: Vec<WindowCandidate> = order.iter().filter_map(|handle| candidate(*handle)).collect();
            let eligible = candidates
                .iter()
                .any(|window| window.visible && !window.owned && window.top_level);
            if eligible {
                first_seen.get_or_insert_with(Instant::now);
            }
            let since_first = first_seen.map_or(Duration::ZERO, |at| at.elapsed());
            match choose(&candidates, &tree, since_first) {
                Choice::Embed(hwnd) => {
                    let window = candidates.iter().find(|window| window.hwnd == hwnd);
                    if let Some(window) = window {
                        return Ok(AppWindow {
                            hwnd: window.hwnd,
                            pid: window.pid,
                            class: window.class.clone(),
                        });
                    }
                }
                Choice::ClickPlay(button) => {
                    let launcher = candidates.iter().find(|window| window.play_button == Some(button));
                    click(button);
                    if let Some(launcher) = launcher {
                        // A launcher is clicked once and is never the wallpaper itself.
                        clicked.insert(launcher.hwnd as isize);
                        order.retain(|handle| *handle as u64 != launcher.hwnd);
                        tracing::info!(pid = launcher.pid, "application launcher clicked");
                    }
                }
                Choice::Wait => {}
            }
            if tree.len() == 1 && matches!(self.child.try_wait(), Ok(Some(_))) && candidates.is_empty() {
                return Err(AppWindowError::Exited);
            }
            if Instant::now() >= deadline {
                return Err(AppWindowError::Timeout);
            }
            if wait_pumping(LOOK_EVERY) {
                return Err(AppWindowError::Platform(PlatformError::Failed {
                    context: "wait for the application's window",
                    message: "the message loop was asked to quit".to_owned(),
                }));
            }
        }
    }

    fn finish_waiting(&mut self) {
        if let Some(hook) = self.hook.take() {
            // SAFETY: `hook` came from a successful SetWinEventHook and is removed once, here.
            let _ = unsafe { UnhookWinEvent(hook) };
        }
        NOTED.with(|noted| noted.borrow_mut().clear());
    }

    /// Makes `window` a borderless child of `surface` (the window handle of the desktop surface) that fills the surface's
    /// client area, without taking the keyboard focus. `rect` is the surface's rectangle on the virtual screen, only used
    /// for its size when the surface's client area cannot be read. The program's window is asked to answer first, so a
    /// hung program is refused instead of blocking this thread.
    ///
    /// # Errors
    /// When the window does not answer, is gone, or the OS refuses to change its parent.
    pub fn embed(&self, window: &AppWindow, surface: u64, rect: [i32; 4]) -> Result<(), PlatformError> {
        let hwnd = handle_of(window.hwnd as isize);
        let parent = handle_of(surface as isize);
        if !answers(hwnd) {
            return Err(PlatformError::Failed {
                context: "embed the application's window",
                message: "the window does not answer".to_owned(),
            });
        }
        // Hidden while it is restyled and moved, so no frame flashes on the desktop.
        // SAFETY: plain window handle and flags; the position is queued for the window's own thread, never waited for.
        let _ = unsafe {
            SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            )
        };
        let style = window_long(hwnd, GWL_STYLE);
        let ex_style = window_long(hwnd, GWL_EXSTYLE);
        set_window_long(hwnd, GWL_STYLE, embedded_style(style));
        set_window_long(hwnd, GWL_EXSTYLE, embedded_ex_style(ex_style));
        // SAFETY: both handles are windows; the parent belongs to this thread and the child to the program.
        if let Err(error) = unsafe { SetParent(hwnd, Some(parent)) } {
            // The window stays what it was.
            set_window_long(hwnd, GWL_STYLE, style);
            set_window_long(hwnd, GWL_EXSTYLE, ex_style);
            return Err(os_error("SetParent for the application's window", &error));
        }
        let (width, height) = client_size(parent, rect);
        // SAFETY: plain window handle and integers; queued for the window's own thread, shown without activation.
        unsafe {
            SetWindowPos(
                hwnd,
                None,
                0,
                0,
                width,
                height,
                SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS,
            )
        }
        .map_err(|error| os_error("SetWindowPos for the application's window", &error))
    }

    /// The rectangle of the window `hwnd` on the virtual screen (left, top, right, bottom), `None` when the handle names no
    /// window. A read-only query: it shows where an embedded window really is, whatever the program did to it.
    #[must_use]
    pub fn screen_rect(hwnd: u64) -> Option<[i32; 4]> {
        let mut rect = RECT::default();
        // SAFETY: `rect` is a valid out pointer; a handle that names no window only makes the call fail.
        unsafe { GetWindowRect(handle_of(hwnd as isize), &mut rect) }.ok()?;
        Some([rect.left, rect.top, rect.right, rect.bottom])
    }

    /// Posts the legacy messages of `event` to the embedded window `hwnd` and to its first child (`rect` is the surface's
    /// rectangle on the virtual screen). The messages are posted, never sent: the program's thread is not waited for, and a
    /// window that is gone only makes the post fail. Only the program's own embedded window and its child are targets: no
    /// process handle and no other program's window. Nothing about the event is logged (T-04-45, T-04-171).
    pub fn post_input(hwnd: u64, event: &InputEvent, rect: [i32; 4]) {
        if hwnd == 0 {
            return;
        }
        let messages = input_messages(event, rect);
        if messages.is_empty() {
            return;
        }
        // SAFETY: a read-only query on a window handle; a window that is gone only makes it fail.
        let child = unsafe { GetWindow(handle_of(hwnd as isize), GW_CHILD) }
            .ok()
            .map(|child| child.0 as isize as u64);
        for target in input_targets(hwnd, child) {
            for &(message, wparam, lparam) in &messages {
                // SAFETY: plain integers and a window handle of the program; PostMessageW validates the handle and fails for
                // a window that is gone, which needs no handling: the location watch reports a destroyed window.
                let _ = unsafe {
                    PostMessageW(
                        Some(handle_of(target as isize)),
                        message,
                        WPARAM(wparam),
                        LPARAM(lparam),
                    )
                };
            }
        }
    }

    /// Hides the embedded window `hwnd` without activating anything and without touching the program: the surface shows
    /// what it holds behind it. The change is queued for the window's own thread and never waited for.
    pub fn hide(hwnd: u64) {
        show_window(hwnd, false);
    }

    /// Shows the embedded window `hwnd` again, without activating it; queued like [`AppProcess::hide`].
    pub fn show(hwnd: u64) {
        show_window(hwnd, true);
    }

    /// Whether the window `hwnd` is visible, itself and every window above it: a read-only query.
    #[must_use]
    pub fn is_shown(hwnd: u64) -> bool {
        // SAFETY: a read-only query on a window handle; a handle that names no window answers false.
        hwnd != 0 && unsafe { IsWindowVisible(handle_of(hwnd as isize)) }.as_bool()
    }

    /// Fits `window` to the surface after the surface moved or changed its size (`rect` is its new rectangle on the
    /// virtual screen); the position is queued and never waited for.
    pub fn move_to(&self, window: &AppWindow, surface: u64, rect: [i32; 4]) {
        WATCH.with(|watch| {
            if let Ok(mut watch) = watch.try_borrow_mut()
                && let Some(state) = watch.as_mut()
            {
                state.rect = rect;
            }
        });
        if let Err(error) = fit(handle_of(window.hwnd as isize), handle_of(surface as isize), rect) {
            tracing::debug!(%error, "cannot fit the application's window to the surface");
        }
    }

    /// Watches the embedded `window` (its process, nothing else): a program that moves or resizes it out of the surface
    /// has it put back at once, at most [`crate::app::MAX_CORRECTIONS`] times within [`crate::app::CORRECTION_WINDOW`], and
    /// `wake` is called (from this thread, inside its message loop) when the corrections are used up, the window is
    /// destroyed or the program ends. Call it again for a window the program made anew; the corrections already used
    /// stay counted. The hooks only react to the window's own process, so the shell's busy threads never wake the
    /// renderer (D-11: no polling).
    pub fn watch_location(
        &mut self,
        window: &AppWindow,
        surface: u64,
        rect: [i32; 4],
        wake: Arc<dyn Fn() + Send + Sync>,
    ) {
        self.stop_watching();
        WATCH.with(|watch| {
            let mut watch = watch.borrow_mut();
            let budget = watch.take().map(|old| old.budget).unwrap_or_default();
            *watch = Some(Watch {
                window: window.hwnd as isize,
                surface: surface as isize,
                rect,
                budget,
                fighting: false,
                destroyed: false,
                wake: Arc::clone(&wake),
            });
        });
        for event in [EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_DESTROY] {
            // SAFETY: the callback is a plain function that lives for the whole process and only touches this thread's
            // state; out-of-context hooks run it on this thread, inside its message loop. The hooks are removed in
            // `stop_watching`, which `Drop` also runs.
            let hook = unsafe {
                SetWinEventHook(
                    event,
                    event,
                    None,
                    Some(watch_window),
                    window.pid,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            if hook.is_invalid() {
                tracing::warn!(event, "cannot install the hook that watches the application's window");
            } else {
                self.watch_hooks.push(hook);
            }
        }
        self.watch_exit(wake);
    }

    /// What the watch noticed since it was last asked, the most important first: a window that keeps moving, a program
    /// that has ended, a window that was destroyed. Never reports one thing twice.
    pub fn take_watch_event(&mut self) -> WatchEvent {
        let (fighting, destroyed) = WATCH.with(|watch| {
            watch.try_borrow_mut().ok().map_or((false, false), |mut watch| {
                watch.as_mut().map_or((false, false), |state| {
                    (state.fighting, std::mem::take(&mut state.destroyed))
                })
            })
        });
        if fighting {
            return WatchEvent::Fighting;
        }
        // The program's process ended; the program is over only when nothing it started runs either.
        if self
            .exited
            .as_ref()
            .is_some_and(|flag| flag.swap(false, Ordering::SeqCst))
            && process_tree(self.child.id()).is_ok_and(|tree| tree.len() == 1)
        {
            return WatchEvent::Exited;
        }
        if destroyed {
            return WatchEvent::Destroyed;
        }
        WatchEvent::Quiet
    }

    /// Waits for the started process on a thread of its own (a handle wait, not polling) and wakes the renderer when it ends.
    fn watch_exit(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        if self.exited.is_some() {
            return;
        }
        let handle = match self.child.as_handle().try_clone_to_owned() {
            Ok(handle) => handle,
            Err(error) => {
                tracing::warn!(%error, "cannot watch for the application's end");
                return;
            }
        };
        let flag = Arc::new(AtomicBool::new(false));
        let thread_flag = Arc::clone(&flag);
        let spawned = std::thread::Builder::new().name("app-exit".to_owned()).spawn(move || {
            // SAFETY: `handle` is this thread's own duplicate of the process handle and stays open until the thread ends.
            let _ = unsafe { WaitForSingleObject(HANDLE(handle.as_raw_handle()), INFINITE) };
            thread_flag.store(true, Ordering::SeqCst);
            wake();
        });
        match spawned {
            Ok(_) => self.exited = Some(flag),
            Err(error) => tracing::warn!(%error, "cannot start the thread that watches for the application's end"),
        }
    }

    fn stop_watching(&mut self) {
        for hook in self.watch_hooks.drain(..) {
            // SAFETY: `hook` came from a successful SetWinEventHook and is removed once, here.
            let _ = unsafe { UnhookWinEvent(hook) };
        }
    }
}

impl Drop for AppProcess {
    fn drop(&mut self) {
        self.finish_waiting();
        self.stop_watching();
        WATCH.with(|watch| {
            if let Ok(mut watch) = watch.try_borrow_mut() {
                *watch = None;
            }
        });
        // The whole tree ends now, not when the handle closes a moment later, so that nothing outlives the surface.
        if let Err(error) = self.job.terminate_all() {
            tracing::warn!(%error, "cannot end the application's processes");
        }
        let _ = self.child.wait();
    }
}

/// Installs the hook that hears of new windows while one is awaited.
fn note_hook() -> Option<HWINEVENTHOOK> {
    // SAFETY: the callback is a plain function that lives for the whole process and only touches this thread's
    // state; out-of-context hooks run it on this thread, inside the message pumping of the wait. The hook is
    // removed in `finish_waiting` or in `Drop`.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_CREATE,
            EVENT_OBJECT_SHOW,
            None,
            Some(note_window),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if hook.is_invalid() {
        tracing::warn!("cannot install the window hook, the application's window is looked for by scanning only");
        None
    } else {
        Some(hook)
    }
}

/// Queues the hiding or showing of the window `hwnd`; never activates it and never waits for its program.
fn show_window(hwnd: u64, shown: bool) {
    if hwnd == 0 {
        return;
    }
    let visibility = if shown { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
    // SAFETY: plain window handle and flags; the change is queued for the window's own thread, never waited for.
    if let Err(error) = unsafe {
        SetWindowPos(
            handle_of(hwnd as isize),
            None,
            0,
            0,
            0,
            0,
            visibility | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        )
    } {
        tracing::debug!(%error, shown, "cannot change the visibility of the application's window");
    }
}

/// Queues the window's position and size to fill the surface's client area; never waits for the program.
fn fit(hwnd: HWND, surface: HWND, rect: [i32; 4]) -> windows::core::Result<()> {
    let (width, height) = client_size(surface, rect);
    // SAFETY: plain window handle and integers; queued for the window's own thread.
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        )
    }
}

/// Whether the window is anywhere but filling the surface's client area: its rectangle on the screen against the
/// surface's client origin and size.
fn misplaced(hwnd: HWND, surface: HWND, rect: [i32; 4]) -> bool {
    let mut actual = RECT::default();
    // SAFETY: `actual` is a valid out pointer; a window that is gone only makes the call fail.
    if unsafe { GetWindowRect(hwnd, &mut actual) }.is_err() {
        return false;
    }
    let mut origin = POINT::default();
    // SAFETY: `origin` is a valid out pointer.
    if !unsafe { ClientToScreen(surface, &mut origin) }.as_bool() {
        return false;
    }
    let (width, height) = client_size(surface, rect);
    [actual.left, actual.top, actual.right, actual.bottom] != [origin.x, origin.y, origin.x + width, origin.y + height]
}

/// The location watch: the embedded window moved or changed its size, or was destroyed. A window out of place is put
/// back while the budget allows; past it the renderer is told once and the window is left alone.
unsafe extern "system" fn watch_window(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if hwnd.is_invalid() || id_object != OBJID_WINDOW.0 || id_child != 0 {
        return;
    }
    // A short borrow: the wake runs after it ends.
    let wake = WATCH.with(|watch| {
        let mut watch = watch.try_borrow_mut().ok()?;
        let state = watch.as_mut()?;
        if state.window == 0 || hwnd.0 as isize != state.window {
            return None;
        }
        match event {
            EVENT_OBJECT_DESTROY => {
                state.window = 0;
                state.destroyed = true;
                Some(Arc::clone(&state.wake))
            }
            EVENT_OBJECT_LOCATIONCHANGE if !state.fighting => {
                let surface = handle_of(state.surface);
                if !misplaced(hwnd, surface, state.rect) {
                    return None;
                }
                if state.budget.allow(Instant::now()) {
                    match fit(hwnd, surface, state.rect) {
                        Ok(()) => tracing::info!("application window put back"),
                        Err(error) => tracing::debug!(%error, "cannot put the application's window back"),
                    }
                    None
                } else {
                    state.fighting = true;
                    tracing::warn!("the application keeps moving its window, it is not put back any more");
                    Some(Arc::clone(&state.wake))
                }
            }
            _ => None,
        }
    });
    if let Some(wake) = wake {
        wake();
    }
}

/// The process id and every process below it.
fn process_tree(root: u32) -> Result<Vec<u32>, PlatformError> {
    Ok(descendants(root, &process_parents()?))
}

fn handle_of(value: isize) -> HWND {
    HWND(value as *mut c_void)
}

fn noted_windows() -> Vec<isize> {
    NOTED.with(|noted| std::mem::take(&mut *noted.borrow_mut()))
}

/// Every top-level window, topmost first.
fn top_level_windows() -> Vec<isize> {
    let mut windows: Vec<isize> = Vec::new();
    // SAFETY: the callback only touches the Vec behind the pointer passed here, which outlives the synchronous call.
    let _ = unsafe { EnumWindows(Some(collect_window), LPARAM(&raw mut windows as isize)) };
    windows
}

unsafe extern "system" fn collect_window(hwnd: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the address of the Vec that `top_level_windows` passed to EnumWindows and keeps alive for the
    // whole synchronous enumeration.
    let list = unsafe { &mut *(data.0 as *mut Vec<isize>) };
    list.push(hwnd.0 as isize);
    true.into()
}

/// Remembers a window that was created or shown; every program's windows are announced, so nothing is asked of them here.
unsafe extern "system" fn note_window(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if hwnd.is_invalid() || id_object != OBJID_WINDOW.0 || id_child != 0 {
        return;
    }
    NOTED.with(|noted| {
        if let Ok(mut noted) = noted.try_borrow_mut()
            && noted.len() < MAX_NOTED
            && !noted.contains(&(hwnd.0 as isize))
        {
            noted.push(hwnd.0 as isize);
        }
    });
}

fn is_alive(handle: isize) -> bool {
    // SAFETY: read-only query on a window handle; a stale handle only makes it answer false.
    unsafe { IsWindow(Some(handle_of(handle))) }.as_bool()
}

fn owner_pid(handle: isize) -> Option<u32> {
    let mut pid = 0_u32;
    // SAFETY: read-only query with a valid out pointer.
    let thread = unsafe { GetWindowThreadProcessId(handle_of(handle), Some(&raw mut pid)) };
    (thread != 0 && pid != 0).then_some(pid)
}

fn class_of(hwnd: HWND) -> String {
    let mut buffer = [0_u16; 256];
    // SAFETY: the buffer is valid for writes of its whole length.
    let length = unsafe { GetClassNameW(hwnd, &mut buffer) };
    String::from_utf16_lossy(&buffer[..usize::try_from(length).unwrap_or(0)])
}

/// What [`choose`] needs to know about one window.
fn candidate(handle: isize) -> Option<WindowCandidate> {
    let hwnd = handle_of(handle);
    let pid = owner_pid(handle)?;
    // SAFETY: read-only queries on a window handle; a window that went away only makes them answer false or none.
    let (visible, owned, parent) = unsafe {
        (
            IsWindowVisible(hwnd).as_bool(),
            GetWindow(hwnd, GW_OWNER).is_ok(),
            GetAncestor(hwnd, GA_PARENT),
        )
    };
    // A top-level window's parent is the desktop window (or none).
    // SAFETY: no argument.
    let desktop = unsafe { GetDesktopWindow() };
    let top_level = parent.is_invalid() || parent == desktop;
    // SAFETY: read-only search among the children of a window; the strings are static.
    let button = unsafe { FindWindowExW(Some(hwnd), None, w!("Button"), w!("Play!")) }.ok();
    Some(WindowCandidate {
        hwnd: handle as u64,
        pid,
        class: class_of(hwnd),
        visible,
        owned,
        top_level,
        play_button: button.map(|button| button.0 as isize as u64),
    })
}

/// Clicks a button of the program with a message to the button (not input). A button whose program is slow to answer
/// still gets the message; the wait for the answer is short.
fn click(button: u64) {
    let mut result = 0_usize;
    // SAFETY: `result` is a valid out pointer; the timeout keeps a hung program from blocking this thread.
    let _ = unsafe {
        SendMessageTimeoutW(
            handle_of(button as isize),
            BM_CLICK,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            ANSWER_WITHIN_MS,
            Some(&mut result),
        )
    };
}

/// Whether the window's program answers a message within [`ANSWER_WITHIN_MS`].
fn answers(hwnd: HWND) -> bool {
    let mut result = 0_usize;
    // SAFETY: `result` is a valid out pointer; the timeout and SMTO_ABORTIFHUNG keep a hung program from blocking.
    let sent = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            ANSWER_WITHIN_MS,
            Some(&mut result),
        )
    };
    sent.0 != 0
}

fn window_long(hwnd: HWND, index: windows::Win32::UI::WindowsAndMessaging::WINDOW_LONG_PTR_INDEX) -> u32 {
    // SAFETY: reading a style of a window handle; an invalid handle only makes the call return 0.
    (unsafe { GetWindowLongPtrW(hwnd, index) }) as u32
}

fn set_window_long(hwnd: HWND, index: windows::Win32::UI::WindowsAndMessaging::WINDOW_LONG_PTR_INDEX, value: u32) {
    // SAFETY: changes a style of a window handle; the return value is the old value, which is not needed.
    // SetWindowLongPtrW takes isize on 64-bit Windows and is SetWindowLongW, which takes i32, on 32-bit Windows, so the cast follows the pointer width.
    let _ = unsafe { SetWindowLongPtrW(hwnd, index, value as _) };
}

/// The size of the surface's client area, else the size of `rect`, never below one pixel.
fn client_size(surface: HWND, rect: [i32; 4]) -> (i32, i32) {
    let mut client = RECT::default();
    // SAFETY: `client` is a valid out pointer.
    let read = unsafe { GetClientRect(surface, &mut client) }.is_ok();
    let (width, height) = if read && client.right > client.left && client.bottom > client.top {
        (client.right - client.left, client.bottom - client.top)
    } else {
        (rect[2] - rect[0], rect[3] - rect[1])
    };
    (width.max(1), height.max(1))
}
