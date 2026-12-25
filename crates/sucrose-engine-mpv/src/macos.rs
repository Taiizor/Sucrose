//! The macOS video output of a [`Player`](crate::player::Player): libmpv's render API drawing with OpenGL into the
//! desktop surface's view. mpv has no `--wid` here (06-RESEARCH Pattern 2).
//!
//! Who calls what follows render.h: a render thread of its own owns the GL context and the mpv render context, creates,
//! uses and frees the latter with the former current, and calls nothing of libmpv but `mpv_render_*`. mpv's update
//! callback only wakes that thread. The main thread sets the context up on the view and never calls mpv here.

#![allow(
    deprecated,
    reason = "NSOpenGL is deprecated since macOS 10.14 and still ships; the pinned libmpv has no Metal render API, 06-RESEARCH Pattern 2"
)]

use std::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr::{self, NonNull},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
};

use block2::RcBlock;
use libloading::Library;
use objc2::{
    AnyThread, MainThreadMarker, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{
    NSOpenGLContext, NSOpenGLContextParameter, NSOpenGLPFAAccelerated, NSOpenGLPFADoubleBuffer,
    NSOpenGLPFAOpenGLProfile, NSOpenGLPFARendererID, NSOpenGLPixelFormat, NSOpenGLPixelFormatAttribute,
    NSOpenGLProfileVersion3_2Core, NSView, NSViewFrameDidChangeNotification,
    NSWindowDidChangeBackingPropertiesNotification, NSWindowDidChangeOcclusionStateNotification,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSNotificationName};

use crate::{
    loader::Mpv,
    player::{Handle, PlayerError, error_text},
    sys,
};

/// `kCGLRendererGenericFloatID` of CGLRenderers.h: Apple's software renderer, the only one a virtual machine without
/// a GPU offers (06-PROBE.md, gl_context).
const SOFTWARE_RENDERER: NSOpenGLPixelFormatAttribute = 0x0002_0400;

/// Where mpv's OpenGL functions come from.
const OPENGL: &str = "/System/Library/Frameworks/OpenGL.framework/OpenGL";

/// Which OpenGL renderer the context has, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Renderer {
    Hardware,
    Software,
}

impl Renderer {
    fn name(self) -> &'static str {
        match self {
            Self::Hardware => "hardware",
            Self::Software => "software",
        }
    }
}

/// Why the render thread is awake.
#[derive(Debug, Default)]
struct Signal {
    /// mpv's update callback ran.
    update: bool,
    /// The view or how it is shown has changed: the frame is drawn again, also while playback is paused.
    resized: bool,
    /// The presenter is being stopped.
    stop: bool,
}

/// What the render thread and the main thread share.
struct Shared {
    /// Made current by the render thread alone. The main thread only tells it about its view, under `draw`.
    context: Retained<NSOpenGLContext>,
    renderer: Renderer,
    /// Held while the context is drawn with or updated.
    draw: Mutex<()>,
    /// Held by the main thread while it waits for `draw`, and passed by the render thread before it takes `draw`, so
    /// that a render thread that always has a frame to draw cannot keep the main thread waiting.
    turnstile: Mutex<()>,
    signal: Mutex<Signal>,
    wake: Condvar,
    /// The view's size in backing pixels (see [`pack`]); a Retina view has more of them than points.
    backing: AtomicU64,
    /// The frames mpv asked for that were drawn.
    frames: AtomicU64,
    /// The size of the last frame put on the view (see [`pack`]).
    drawn: AtomicU64,
    /// How many files mpv has loaded, counted by the player's event thread: the first frame of each is logged.
    loads: Arc<AtomicU64>,
    /// The value of `loads` whose first frame is on the view.
    shown_load: AtomicU64,
}

// SAFETY: `context` is the only member that is not thread safe by itself. It is set up on the main thread before the
// render thread exists, and the render thread alone makes it current and draws. The main thread uses it again only
// through `follow`, whose observers are registered once the render thread has answered; from then on both threads use it
// only while `draw` is held.
unsafe impl Send for Shared {}
// SAFETY: see the Send impl.
unsafe impl Sync for Shared {}

impl Shared {
    /// Changes what the render thread is woken for, and wakes it.
    fn signal(&self, change: impl FnOnce(&mut Signal)) {
        change(&mut self.signal.lock().unwrap_or_else(PoisonError::into_inner));
        self.wake.notify_one();
    }

    /// Sleeps until there is something to do and says whether the view was resized; `None` when the thread has to end.
    /// No other lock is held meanwhile.
    fn wait(&self) -> Option<bool> {
        let mut signal = self.signal.lock().unwrap_or_else(PoisonError::into_inner);
        while !signal.update && !signal.resized && !signal.stop {
            signal = self.wake.wait(signal).unwrap_or_else(PoisonError::into_inner);
        }
        signal.update = false;
        let resized = std::mem::take(&mut signal.resized);
        (!signal.stop).then_some(resized)
    }

    fn lock_draw(&self) -> MutexGuard<'_, ()> {
        self.draw.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_turnstile(&self) -> MutexGuard<'_, ()> {
        self.turnstile.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The view or how it is shown has changed: tells the context, stores the view's size and has the render thread
    /// draw at it. AppKit posts the notifications that lead here on the main thread; elsewhere nothing happens.
    fn follow(&self, view: &NSView) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        {
            // Waits for the frame being drawn, never longer: `draw` is not held while the render thread sleeps.
            let _turn = self.lock_turnstile();
            let _draw = self.lock_draw();
            self.context.update(mtm);
            self.backing.store(backing_size(view), Ordering::SeqCst);
        }
        self.signal(|signal| signal.resized = true);
    }
}

/// What NSNotificationCenter gives back for a block observer, and takes to remove it.
type Observer = Retained<ProtocolObject<dyn NSObjectProtocol>>;

/// Has `shared` follow `view` whenever `sender` posts `name`.
fn observer(name: &NSNotificationName, sender: &AnyObject, shared: &Arc<Shared>, view: &Retained<NSView>) -> Observer {
    let shared = Arc::clone(shared);
    let view = view.clone();
    let block = RcBlock::new(move |_: NonNull<NSNotification>| autoreleasepool(|_| shared.follow(&view)));
    // SAFETY: `sender` is the object that posts `name`. With no queue the block runs on the posting thread, which for
    // the notifications of a view and its window is the main thread, the one that may use the view it holds.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(name),
            Some(sender),
            None,
            &block,
        )
    }
}

/// The render thread of one player and the observers that follow its view. Dropping it (or [`Presenter::stop`]) frees
/// mpv's render context, which has to happen before the mpv handle is destroyed (render.h).
pub(crate) struct Presenter {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    observers: Vec<Observer>,
}

// SAFETY: the observer tokens are the only members that are not thread safe by type. They are only handed to
// `removeObserver:`, which NSNotificationCenter accepts on any thread, and released.
unsafe impl Send for Presenter {}
// SAFETY: see the Send impl; no method that takes `&self` touches the tokens.
unsafe impl Sync for Presenter {}

impl Presenter {
    /// Puts an OpenGL context on the view `view` (the surface's native handle) and starts the render thread that draws
    /// the frames of `handle`, an initialized instance with `vo=libmpv`, into it. Returns once mpv's render context
    /// exists, so that a file loaded afterwards finds its video output. `loads` counts the files mpv loaded.
    ///
    /// Only the process main thread can; on an error no thread and no context is left behind.
    pub(crate) fn create(
        mpv: &Arc<Mpv>,
        handle: Handle,
        view: u64,
        loads: Arc<AtomicU64>,
    ) -> Result<Self, PlayerError> {
        let Some(mtm) = MainThreadMarker::new() else {
            return Err(refused("AppKit runs only on the process main thread"));
        };
        autoreleasepool(|_| {
            let view = surface_view(view).ok_or_else(|| refused("there is no view to draw into"))?;
            // Before the context gets the view: its framebuffer then has the pixels of a Retina display, not its points.
            view.setWantsBestResolutionOpenGLSurface(true);
            let (context, renderer) = opengl_context()?;
            context.setView(Some(&view), mtm);
            context.update(mtm);
            set_swap_interval(&context, 1);

            let shared = Arc::new(Shared {
                context,
                renderer,
                draw: Mutex::new(()),
                turnstile: Mutex::new(()),
                signal: Mutex::new(Signal::default()),
                wake: Condvar::new(),
                backing: AtomicU64::new(backing_size(&view)),
                frames: AtomicU64::new(0),
                drawn: AtomicU64::new(0),
                loads,
                shown_load: AtomicU64::new(0),
            });
            let (ready, answer) = mpsc::channel();
            let thread = {
                let shared = Arc::clone(&shared);
                let mpv = Arc::clone(mpv);
                thread::Builder::new()
                    .name("mpv-render".to_owned())
                    .spawn(move || render_thread(&shared, &mpv, handle, &ready))
                    .map_err(|error| refused(format!("cannot start the render thread: {error}")))?
            };
            // From here on dropping the presenter ends the thread, whatever it answers.
            let mut presenter = Self {
                shared,
                thread: Some(thread),
                observers: Vec::new(),
            };
            match answer.recv() {
                Ok(Ok(())) => {}
                Ok(Err(message)) => return Err(refused(message)),
                Err(mpsc::RecvError) => return Err(refused("the render thread ended before it was ready")),
            }
            presenter.observe(&view);
            Ok(presenter)
        })
    }

    /// Follows the view: a new frame of it (`sucrose_platform::move_surface`), a new backing scale of its window, and its
    /// window becoming visible or hidden (the context was put on the view before the run loop had shown the window).
    fn observe(&mut self, view: &Retained<NSView>) {
        view.setPostsFrameChangedNotifications(true);
        // SAFETY: a constant of AppKit that is never written.
        let resized = unsafe { NSViewFrameDidChangeNotification };
        self.observers.push(observer(resized, view, &self.shared, view));
        if let Some(window) = view.window() {
            // SAFETY: a constant of AppKit that is never written.
            let rescaled = unsafe { NSWindowDidChangeBackingPropertiesNotification };
            self.observers.push(observer(rescaled, &window, &self.shared, view));
            // SAFETY: a constant of AppKit that is never written.
            let shown = unsafe { NSWindowDidChangeOcclusionStateNotification };
            self.observers.push(observer(shown, &window, &self.shared, view));
        }
    }

    /// Whether a frame of the file mpv loaded last is on the view.
    pub(crate) fn shows_newest_file(&self) -> bool {
        self.shared.shown_load.load(Ordering::SeqCst) == self.shared.loads.load(Ordering::SeqCst)
    }

    /// The frames drawn that mpv asked for.
    #[cfg(feature = "test-support")]
    pub(crate) fn rendered_frames(&self) -> u64 {
        self.shared.frames.load(Ordering::SeqCst)
    }

    /// The size in pixels of the last frame put on the view; zero before the first.
    #[cfg(feature = "test-support")]
    pub(crate) fn rendered_size(&self) -> (u32, u32) {
        split(self.shared.drawn.load(Ordering::SeqCst))
    }

    /// Removes the observers and ends the render thread, which frees mpv's render context with the GL context current.
    /// Safe to call again.
    pub(crate) fn stop(&mut self) {
        for observer in self.observers.drain(..) {
            // SAFETY: the token is the one `addObserverForName:object:queue:usingBlock:` gave.
            unsafe { NSNotificationCenter::defaultCenter().removeObserver((*observer).as_ref()) };
        }
        let Some(thread) = self.thread.take() else {
            return;
        };
        self.shared.signal(|signal| signal.stop = true);
        if thread.join().is_err() {
            tracing::warn!("the mpv render thread panicked");
        }
    }
}

impl Drop for Presenter {
    fn drop(&mut self) {
        self.stop();
    }
}

fn refused(message: impl Into<String>) -> PlayerError {
    PlayerError::RenderContext {
        message: message.into(),
    }
}

/// The view behind a surface's native handle.
fn surface_view(handle: u64) -> Option<Retained<NSView>> {
    let view = ptr::with_exposed_provenance_mut::<NSView>(usize::try_from(handle).ok()?);
    // SAFETY: the handle is the one of a live DesktopSurface, the exposed address of the view it owns, and the
    // renderer drops the engine before the surface (null is answered with None). Called on the main thread only.
    unsafe { Retained::retain(view) }
}

/// A double buffered OpenGL 3.2 core context whose renderer is chosen by the attributes of `renderer`.
fn context_with(renderer: &[NSOpenGLPixelFormatAttribute]) -> Option<Retained<NSOpenGLContext>> {
    let mut attributes = vec![
        NSOpenGLPFAOpenGLProfile,
        NSOpenGLProfileVersion3_2Core,
        NSOpenGLPFADoubleBuffer,
    ];
    attributes.extend_from_slice(renderer);
    attributes.push(0);
    let first = NonNull::new(attributes.as_mut_ptr())?;
    // SAFETY: `first` points to a list of attributes ended by 0, which outlives the call.
    let format = unsafe { NSOpenGLPixelFormat::initWithAttributes(NSOpenGLPixelFormat::alloc(), first) }?;
    NSOpenGLContext::initWithFormat_shareContext(NSOpenGLContext::alloc(), &format, None)
}

/// The GPU's context, or else the software renderer's.
fn opengl_context() -> Result<(Retained<NSOpenGLContext>, Renderer), PlayerError> {
    if let Some(context) = context_with(&[NSOpenGLPFAAccelerated]) {
        return Ok((context, Renderer::Hardware));
    }
    if let Some(context) = context_with(&[NSOpenGLPFARendererID, SOFTWARE_RENDERER]) {
        return Ok((context, Renderer::Software));
    }
    Err(refused(
        "no OpenGL 3.2 core context: neither the accelerated pixel format nor the one of the Apple software renderer gave one",
    ))
}

/// How many display refreshes a swap waits for.
fn set_swap_interval(context: &NSOpenGLContext, interval: i32) {
    // SAFETY: `setValues:forParameter:` reads one GLint (an i32) for the swap interval. It is sent by hand because the
    // binding's method needs the objc2-open-gl crate, which is not in the lock file.
    let () = unsafe {
        msg_send![context, setValues: &raw const interval, forParameter: NSOpenGLContextParameter::SwapInterval]
    };
}

/// Width and height in one value, so that both are always read together.
fn pack(width: u32, height: u32) -> u64 {
    (u64::from(width) << 32) | u64::from(height)
}

/// The width and height [`pack`] put together.
fn split(size: u64) -> (u32, u32) {
    // The cast keeps the low 32 bits, which are the height.
    ((size >> 32) as u32, size as u32)
}

/// The size of the view's framebuffer, at least one pixel each way (mpv has to get every frame it asks to draw).
fn backing_size(view: &NSView) -> u64 {
    let size = view.convertRectToBacking(view.bounds()).size;
    // A float cast saturates, and view sizes are far inside the range of u32.
    let pixels = |length: f64| length.round().max(1.0) as u32;
    pack(pixels(size.width), pixels(size.height))
}

/// The address of an OpenGL function, or null when the framework has no such symbol.
///
/// # Safety
/// `name` is null or a NUL-terminated string.
unsafe extern "C" fn proc_address(_context: *mut c_void, name: *const c_char) -> *mut c_void {
    static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();
    if name.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Apple's own system framework; loading it has no preconditions.
    let library = LIBRARY.get_or_init(|| unsafe { Library::new(OPENGL) }.ok());
    let Some(library) = library else {
        return ptr::null_mut();
    };
    // SAFETY: not null, and mpv passes a NUL-terminated name.
    let name = unsafe { CStr::from_ptr(name) };
    // SAFETY: the symbol is only handed back as an address; mpv calls it with the signature OpenGL gives that name.
    unsafe { library.get::<*mut c_void>(name.to_bytes_with_nul()) }.map_or(ptr::null_mut(), |symbol| *symbol)
}

/// mpv's update callback: only wakes the render thread, because no mpv function may be called from it (render.h).
///
/// # Safety
/// `shared` points to the [`Shared`] of the context the callback was set on.
unsafe extern "C" fn on_update(shared: *mut c_void) {
    // SAFETY: the render thread keeps its Arc until after it has removed the callback and freed the context.
    let shared = unsafe { &*shared.cast::<Shared>() };
    shared.signal(|signal| signal.update = true);
}

fn param<T>(kind: sys::mpv_render_param_type, data: *mut T) -> sys::mpv_render_param {
    sys::mpv_render_param {
        type_: kind,
        data: data.cast(),
    }
}

/// The entry that ends a parameter list.
fn end_of_params() -> sys::mpv_render_param {
    param(
        sys::mpv_render_param_type_MPV_RENDER_PARAM_INVALID,
        ptr::null_mut::<c_void>(),
    )
}

/// mpv's render context. Made, used and dropped on the render thread while the GL context is current there.
struct RenderContext<'a> {
    mpv: &'a Mpv,
    raw: NonNull<sys::mpv_render_context>,
}

impl<'a> RenderContext<'a> {
    fn create(mpv: &'a Mpv, handle: Handle, shared: &Arc<Shared>) -> Result<Self, String> {
        let mut functions = sys::mpv_opengl_init_params {
            get_proc_address: Some(proc_address),
            get_proc_address_ctx: ptr::null_mut(),
        };
        let mut params = [
            param(
                sys::mpv_render_param_type_MPV_RENDER_PARAM_API_TYPE,
                // mpv only reads the name.
                sys::MPV_RENDER_API_TYPE_OPENGL.as_ptr().cast_mut(),
            ),
            param(
                sys::mpv_render_param_type_MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                &raw mut functions,
            ),
            end_of_params(),
        ];
        let mut raw = ptr::null_mut();
        // SAFETY: the handle is valid and initialized and outlives the context (the player stops the presenter before
        // it destroys the handle); the parameter list is terminated and it and its values outlive the call; this
        // thread has the GL context current.
        let status = unsafe {
            mpv.api
                .mpv_render_context_create(&mut raw, handle.0, params.as_mut_ptr())
        };
        let raw = match NonNull::new(raw) {
            Some(raw) if status >= 0 => raw,
            _ => {
                return Err(format!(
                    "libmpv could not create its OpenGL render context on the {} renderer: {}",
                    shared.renderer.name(),
                    error_text(mpv, status)
                ));
            }
        };
        // SAFETY: the context was just made. The callback's argument is the Shared the render thread holds an Arc of
        // for longer than this value lives. It runs at once, and no lock it takes is held here.
        unsafe {
            mpv.api.mpv_render_context_set_update_callback(
                raw.as_ptr(),
                Some(on_update),
                Arc::as_ptr(shared).cast_mut().cast(),
            );
        }
        Ok(Self { mpv, raw })
    }

    /// What mpv wants after an update callback: whether a frame is due.
    fn frame_due(&self) -> bool {
        // SAFETY: the context is alive, this is the render thread and its GL context is current.
        let flags = unsafe { self.mpv.api.mpv_render_context_update(self.raw.as_ptr()) };
        flags & u64::from(sys::mpv_render_update_flag_MPV_RENDER_UPDATE_FRAME.unsigned_abs()) != 0
    }

    /// Draws the frame mpv has (the previous one when there is no new one) into the view's framebuffer. The error is
    /// mpv's description.
    fn render(&self, width: c_int, height: c_int) -> Result<(), String> {
        let mut target = sys::mpv_opengl_fbo {
            fbo: 0,
            w: width,
            h: height,
            internal_format: 0,
        };
        // The default framebuffer of OpenGL has its first row at the bottom.
        let mut flip: c_int = 1;
        // No waiting inside mpv for the frame's time: the draw lock is held here and the main thread takes it when the
        // view changes. The player sets `video-timing-offset=0`, so mpv hands a frame over at its time instead.
        let mut block: c_int = 0;
        let mut params = [
            param(sys::mpv_render_param_type_MPV_RENDER_PARAM_OPENGL_FBO, &raw mut target),
            param(sys::mpv_render_param_type_MPV_RENDER_PARAM_FLIP_Y, &raw mut flip),
            param(
                sys::mpv_render_param_type_MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                &raw mut block,
            ),
            end_of_params(),
        ];
        // SAFETY: the context is alive, this is the render thread and its GL context is current; the parameter list is
        // terminated and it and its values outlive the call.
        let status = unsafe {
            self.mpv
                .api
                .mpv_render_context_render(self.raw.as_ptr(), params.as_mut_ptr())
        };
        if status < 0 {
            return Err(error_text(self.mpv, status));
        }
        Ok(())
    }

    /// Tells mpv the frame was put on the screen.
    fn report_swap(&self) {
        // SAFETY: as in `frame_due`.
        unsafe { self.mpv.api.mpv_render_context_report_swap(self.raw.as_ptr()) };
    }
}

impl Drop for RenderContext<'_> {
    fn drop(&mut self) {
        // SAFETY: the context is alive and this is the render thread with its GL context current. With the callback
        // removed first no callback can run after this; the context is not used again.
        unsafe {
            self.mpv
                .api
                .mpv_render_context_set_update_callback(self.raw.as_ptr(), None, ptr::null_mut());
            self.mpv.api.mpv_render_context_free(self.raw.as_ptr());
        }
    }
}

/// One wake of the render thread. `failed` says that a render error was logged: one line is enough, not one for every
/// frame.
fn draw(shared: &Shared, context: &RenderContext<'_>, resized: bool, failed: &mut bool) {
    // Lets a main thread that waits for `draw` have it first.
    drop(shared.lock_turnstile());
    let _draw = shared.lock_draw();
    // Asked on every wake: mpv wants the call after its update callback.
    let new_frame = context.frame_due();
    if !new_frame && !resized {
        return;
    }
    let size = shared.backing.load(Ordering::SeqCst);
    let edge = |length: u32| c_int::try_from(length).unwrap_or(c_int::MAX);
    let (width, height) = split(size);
    let (width, height) = (edge(width), edge(height));
    if let Err(error) = context.render(width, height) {
        if !*failed {
            tracing::warn!(%error, "libmpv cannot render a frame");
            *failed = true;
        }
        return;
    }
    shared.context.flushBuffer();
    context.report_swap();
    shared.drawn.store(size, Ordering::SeqCst);
    // A frame drawn again for a new size is not a new one of the file.
    if !new_frame {
        return;
    }
    shared.frames.fetch_add(1, Ordering::SeqCst);
    let loads = shared.loads.load(Ordering::SeqCst);
    if shared.shown_load.swap(loads, Ordering::SeqCst) != loads {
        tracing::info!(
            width,
            height,
            renderer = shared.renderer.name(),
            "mpv rendered first frame"
        );
    }
}

/// The body of the "mpv-render" thread.
fn render_thread(shared: &Arc<Shared>, mpv: &Mpv, handle: Handle, ready: &mpsc::Sender<Result<(), String>>) {
    let context = autoreleasepool(|_| {
        shared.context.makeCurrentContext();
        RenderContext::create(mpv, handle, shared)
    });
    let context = match context {
        Ok(context) => context,
        Err(message) => {
            NSOpenGLContext::clearCurrentContext();
            // The receiver waits for this answer.
            let _ = ready.send(Err(message));
            return;
        }
    };
    let _ = ready.send(Ok(()));
    let mut failed = false;
    while let Some(resized) = shared.wait() {
        // A pool for every frame: what AppKit autoreleases on this thread would otherwise pile up until it ends.
        autoreleasepool(|_| draw(shared, &context, resized, &mut failed));
    }
    autoreleasepool(|_| {
        {
            let _draw = shared.lock_draw();
            drop(context);
        }
        NSOpenGLContext::clearCurrentContext();
    });
}
