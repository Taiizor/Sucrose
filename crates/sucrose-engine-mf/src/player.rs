//! The Media Foundation media engine behind the built-in video player: what its notifications mean ([`Events`], pure and
//! the same on every OS), the reason a format Windows cannot decode is given ([`codec_failure`]) and, on Windows, the
//! engine itself ([`Player`]) with the child window it plays in ([`PlaybackWindow`]).

use std::{
    sync::{Condvar, Mutex, PoisonError},
    time::Duration,
};

use sucrose_core::settings::Stretch;
use sucrose_engine::fit::{fit, pixels};

/// `MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA`.
const EVENT_LOADED_METADATA: u32 = 10;
/// `MF_MEDIA_ENGINE_EVENT_ERROR`.
const EVENT_ERROR: u32 = 5;
/// `MF_MEDIA_ENGINE_EVENT_PLAY`.
const EVENT_PLAY: u32 = 8;
/// `MF_MEDIA_ENGINE_EVENT_PAUSE`.
const EVENT_PAUSE: u32 = 9;
/// `MF_MEDIA_ENGINE_EVENT_SEEKED`.
const EVENT_SEEKED: u32 = 17;
/// `MF_MEDIA_ENGINE_EVENT_ENDED`.
const EVENT_ENDED: u32 = 19;
/// `MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY`.
const EVENT_FIRST_FRAME_READY: u32 = 1009;

/// `MF_MEDIA_ENGINE_ERR_SRC_NOT_SUPPORTED`: the engine cannot play the source's format.
const ERR_SRC_NOT_SUPPORTED: i32 = 4;

/// The HRESULTs that say Media Foundation found no decoder for the file: `MF_E_TOPO_CODEC_NOT_FOUND`,
/// `MF_E_UNSUPPORTED_BYTESTREAM_TYPE`, `MF_E_UNSUPPORTED_FORMAT` and `MF_E_INVALIDMEDIATYPE`.
const NO_DECODER: [u32; 4] = [0xC00D_5212, 0xC00D_36C4, 0xC00D_3E98, 0xC00D_36B4];

/// The reason a video did not start, from the error code Media Foundation reported (`MF_MEDIA_ENGINE_ERR`) and its HRESULT:
/// a format Windows has no decoder for gets the repair hint of D-006 (the codec's Store extension, or mpv); any other error
/// keeps Media Foundation's code and HRESULT so the log says what happened.
#[must_use]
pub fn codec_failure(code: i32, hresult: u32) -> String {
    if code == ERR_SRC_NOT_SUPPORTED || NO_DECODER.contains(&hresult) {
        "Windows cannot decode this video's format; install its codec extension from the Microsoft Store or set Video Player to mpv."
            .to_owned()
    } else {
        format!("Media Foundation could not play this video (error {code}, HRESULT 0x{hresult:08X}).")
    }
}

/// What the media engine's notifications left behind, shared between the thread they arrive on and the threads that read
/// the clock. A notification only updates this; nothing in it calls the media engine.
#[derive(Debug, Default)]
pub struct Events {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct State {
    /// Whether the source's metadata (its streams and native size) is known.
    metadata: bool,
    first_frame: bool,
    failure: Option<String>,
    /// How many notifications the clock cares about arrived so far.
    count: u64,
    /// How many of them [`Events::wait`] reported.
    seen: u64,
    /// How many times the media ended.
    ended: u32,
}

impl Events {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes in one notification: its `event` number and the two parameters Media Foundation gives it (for an error the
    /// error code and the HRESULT).
    pub fn notify(&self, event: u32, param1: usize, param2: u32) {
        let mut state = self.lock();
        match event {
            EVENT_FIRST_FRAME_READY => {
                if !state.first_frame {
                    state.first_frame = true;
                    tracing::info!("media foundation first frame");
                }
            }
            EVENT_ERROR => {
                let code = i32::try_from(param1).unwrap_or(i32::MAX);
                tracing::error!(code, hresult = format_args!("0x{param2:08X}"), "media foundation error");
                // An error after the first frame is only logged: the picture is up, and the restart budget is for starts.
                if !state.first_frame {
                    state.failure = Some(codec_failure(code, param2));
                }
            }
            EVENT_ENDED => state.ended = state.ended.saturating_add(1),
            EVENT_LOADED_METADATA => state.metadata = true,
            EVENT_SEEKED | EVENT_PLAY | EVENT_PAUSE => {}
            _ => return,
        }
        state.count += 1;
        drop(state);
        self.changed.notify_all();
    }

    /// Whether the first frame of the source was shown.
    #[must_use]
    pub fn has_started(&self) -> bool {
        self.lock().first_frame
    }

    /// Whether the metadata of the source (its streams and native size) is known.
    #[must_use]
    pub fn metadata(&self) -> bool {
        self.lock().metadata
    }

    /// Forgets what the previous media left behind: a new source, or a media engine created again after a Heavy pause,
    /// starts without metadata, first frame or failure (the count of ends goes on).
    pub fn reset_media(&self) {
        let mut state = self.lock();
        state.metadata = false;
        state.first_frame = false;
        state.failure = None;
    }

    /// Records that the media engine could not be brought back (for example a Heavy resume that cannot create it), so
    /// the clock thread reports a failed start.
    pub fn fail(&self, reason: String) {
        let mut state = self.lock();
        state.failure = Some(reason);
        state.count += 1;
        drop(state);
        self.changed.notify_all();
    }

    /// Waits up to `timeout` for the metadata of the source; `true` when it is known.
    #[must_use]
    pub fn wait_metadata(&self, timeout: Duration) -> bool {
        let state = self.lock();
        self.changed
            .wait_timeout_while(state, timeout, |state| !state.metadata && state.failure.is_none())
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .metadata
    }

    /// Why the source could not be played, once the engine gave up before its first frame.
    #[must_use]
    pub fn failure(&self) -> Option<String> {
        self.lock().failure.clone()
    }

    /// How many times the media ended.
    #[must_use]
    pub fn ended(&self) -> u32 {
        self.lock().ended
    }

    /// Waits up to `timeout` for a notification the clock cares about; `true` when one arrived since the last call.
    #[must_use]
    pub fn wait(&self, timeout: Duration) -> bool {
        let mut state = self.lock();
        if state.count == state.seen {
            state = self
                .changed
                .wait_timeout_while(state, timeout, |state| state.count == state.seen)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        let arrived = state.count != state.seen;
        state.seen = state.count;
        arrived
    }
}

/// Counts the times a looping video wrapped from its end to its start: Media Foundation does not say, so the position is
/// sampled and a jump back by more than half the duration is a wrap (D-030: the followers follow the master's wraps).
#[derive(Debug, Default)]
pub struct Wraps {
    last: Option<f64>,
    count: u32,
}

impl Wraps {
    /// Takes one reading of the position and returns how many wraps were seen so far. Without a duration nothing counts.
    pub fn sample(&mut self, position_s: f64, duration_s: Option<f64>) -> u32 {
        if let (Some(last), Some(duration)) = (self.last, duration_s)
            && last - position_s > duration / 2.0
        {
            self.count = self.count.saturating_add(1);
        }
        self.last = Some(position_s);
        self.count
    }

    /// Forgets the last reading: a new source or a seek of our own is not a wrap.
    pub fn rebase(&mut self) {
        self.last = None;
    }

    /// The wraps counted so far.
    #[must_use]
    pub fn count(&self) -> u32 {
        self.count
    }
}

/// How long a video that ended still had to play, from the last position reading (`position_s`, taken `age` ago, at
/// `speed`) and its `duration_s`: nothing for a reading older than 0.4 s, at most half a second. Media Foundation reports
/// the end of a video whose audio stream is deselected about a third of a second before its last frames were shown, and a
/// loop that waits this long restarts together with the group's master (D-030).
#[must_use]
pub fn replay_wait(position_s: f64, age: Duration, speed: f64, duration_s: f64) -> Duration {
    const FRESH: Duration = Duration::from_millis(400);
    const LONGEST_S: f64 = 0.5;
    if age > FRESH || !(speed.is_finite() && speed > 0.0) || !duration_s.is_finite() {
        return Duration::ZERO;
    }
    let now_at = position_s + age.as_secs_f64() * speed;
    Duration::from_secs_f64(((duration_s - now_at) / speed).clamp(0.0, LONGEST_S))
}

/// Where the media engine shows the video of one stretch mode: the part of the video as left, top, right, bottom in 0..1
/// of its native size (`UpdateVideoStream`'s source) and the rectangle of the surface the player's window covers as x, y,
/// width, height in whole pixels; the media engine draws the part over the whole window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoPlacement {
    /// The part of the video, in 0..1 of its native size.
    pub source: [f32; 4],
    /// The player's window on the surface: x, y, width, height.
    pub window: (i32, i32, i32, i32),
}

/// The placement of the `native` sized video on the `surface` for `stretch`, from the shared rectangles of
/// `sucrose_engine::fit`, so Media Foundation shows what the built-in GIF renderer does (DESK-05). The window is the fit
/// destination because the media engine in HWND mode ignores the left and top of the destination it is given and draws
/// at the window's top-left (debug mf-stretch-placement-wrong). It also always keeps the part's aspect ratio, so Fill,
/// whose destination has another one, shows the whole video letterboxed inside the surface, like Uniform, until the
/// frame-server mode of plan 04-82.
#[must_use]
pub fn video_placement(stretch: Stretch, native: (u32, u32), surface: (u32, u32)) -> VideoPlacement {
    let (destination, source) = fit(stretch, native, surface);
    let (width, height) = (native.0.max(1) as f32, native.1.max(1) as f32);
    VideoPlacement {
        source: [
            source[0] / width,
            source[1] / height,
            source[2] / width,
            source[3] / height,
        ],
        window: pixels(destination),
    }
}

/// One frame in seconds from `MF_MT_FRAME_RATE` (its numerator in the high half and its denominator in the low half of a
/// 64 bit value), or `None` for a rate that is not a positive ratio.
#[must_use]
pub fn frame_period_of(packed: u64) -> Option<f64> {
    let (numerator, denominator) = (packed >> 32, packed & 0xFFFF_FFFF);
    (numerator > 0 && denominator > 0).then(|| denominator as f64 / numerator as f64)
}

#[cfg(windows)]
pub use imp::{PlaybackWindow, Player};

#[cfg(windows)]
mod imp {
    use std::{
        ffi::c_void,
        path::Path,
        sync::{
            Arc, Mutex, PoisonError, RwLock,
            atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence},
            mpsc,
        },
        thread::{self, JoinHandle},
        time::{Duration, Instant},
    };

    use sucrose_core::settings::Stretch;
    use sucrose_engine::engine::EngineError;
    use sucrose_ipc::protocol::PlaybackSettings;
    use windows::{
        Win32::{
            Foundation::{E_NOINTERFACE, E_POINTER, HINSTANCE, HWND, LPARAM, LRESULT, RECT, S_OK, WPARAM},
            Media::MediaFoundation::{
                CLSID_MFMediaEngineClassFactory, IMFMediaEngine, IMFMediaEngineClassFactory, IMFMediaEngineEx,
                IMFMediaEngineNotify, IMFMediaEngineNotify_Vtbl, MF_MEDIA_ENGINE_CALLBACK,
                MF_MEDIA_ENGINE_PLAYBACK_HWND, MF_MT_FRAME_RATE, MF_MT_MAJOR_TYPE, MF_VERSION, MFARGB,
                MFCreateAttributes, MFMediaType_Audio, MFMediaType_Video, MFSTARTUP_FULL, MFShutdown, MFStartup,
                MFVideoNormalizedRect,
            },
            System::{
                Com::{
                    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                    StructuredStorage::{PropVariantToGUID, PropVariantToUInt64},
                },
                LibraryLoader::GetModuleHandleW,
            },
            UI::WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
                SWP_NOZORDER, SetWindowPos, WM_NCHITTEST, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
                WS_EX_NOACTIVATE, WS_VISIBLE,
            },
        },
        core::{BSTR, GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, w},
    };

    use super::{Events, Wraps, frame_period_of, replay_wait, video_placement};

    /// `ERROR_CLASS_ALREADY_EXISTS`.
    const CLASS_EXISTS: u32 = 1410;

    /// `HTTRANSPARENT`: the child never takes the mouse; the desktop behind it does.
    const HIT_TRANSPARENT: isize = -1;

    unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if message == WM_NCHITTEST {
            return LRESULT(HIT_TRANSPARENT);
        }
        // SAFETY: the arguments are the ones the system passed to this procedure, forwarded unchanged.
        unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
    }

    /// The child window of the desktop surface the media engine plays in. It belongs to the surface thread: it is created,
    /// resized and destroyed there, and only after the media engine was shut down.
    #[derive(Debug)]
    pub struct PlaybackWindow {
        window: HWND,
    }

    impl PlaybackWindow {
        /// Creates a visible child window of the surface `parent` (its handle as the IPC carries it) at 0,0 that lets
        /// the mouse through.
        ///
        /// # Errors
        /// When the window class or the window cannot be created.
        pub fn create(parent: u64, width: u32, height: u32) -> Result<Self, EngineError> {
            let failed = |what: &str, error: windows::core::Error| EngineError::Start {
                reason: format!("the video window could not be created ({what}: {error})"),
            };
            // SAFETY: a null module name returns the handle of this executable.
            let module = unsafe { GetModuleHandleW(None) }.map_err(|error| failed("GetModuleHandleW", error))?;
            let instance = HINSTANCE(module.0);
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: w!("SucroseMfPlayer"),
                ..Default::default()
            };
            // SAFETY: `class` is fully initialized; its procedure and class name live for the whole process.
            if unsafe { RegisterClassExW(&class) } == 0 {
                let error = windows::core::Error::from_thread();
                if error.code() != HRESULT::from_win32(CLASS_EXISTS) {
                    return Err(failed("RegisterClassExW", error));
                }
            }
            let width = i32::try_from(width.max(1)).unwrap_or(i32::MAX);
            let height = i32::try_from(height.max(1)).unwrap_or(i32::MAX);
            let parent = HWND(parent as usize as *mut c_void);
            // SAFETY: the class was registered above and the strings are valid; `parent` is the surface window, owned by
            // this thread, and the child is destroyed before it (see `Drop`).
            let window = unsafe {
                CreateWindowExW(
                    WS_EX_NOACTIVATE,
                    w!("SucroseMfPlayer"),
                    w!("Sucrose video"),
                    WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                    0,
                    0,
                    width,
                    height,
                    Some(parent),
                    None,
                    Some(instance),
                    None,
                )
            }
            .map_err(|error| failed("CreateWindowExW", error))?;
            Ok(Self { window })
        }

        /// Gives the window the surface's new size; the player places it inside the surface again once it knows the video's
        /// size.
        pub fn resize(&self, width: u32, height: u32) {
            let width = i32::try_from(width.max(1)).unwrap_or(i32::MAX);
            let height = i32::try_from(height.max(1)).unwrap_or(i32::MAX);
            // SAFETY: `window` is the child this value created and still owns.
            let moved = unsafe { SetWindowPos(self.window, None, 0, 0, width, height, SWP_NOZORDER | SWP_NOACTIVATE) };
            if let Err(error) = moved {
                tracing::warn!(%error, "cannot resize the video window");
            }
        }

        fn handle(&self) -> u64 {
            self.window.0 as usize as u64
        }
    }

    /// Moves the player's window (owned by the surface thread) to `rect` (x, y, width, height on the surface) without
    /// waiting for that thread: the request is posted to it.
    fn place_window(window: u64, rect: (i32, i32, i32, i32)) -> windows::core::Result<()> {
        let (x, y, width, height) = rect;
        // SAFETY: `window` is the player's child window, destroyed only after the media engine was shut down; an
        // asynchronous request never blocks on the owning thread.
        unsafe {
            SetWindowPos(
                HWND(window as usize as *mut c_void),
                None,
                x,
                y,
                width.max(1),
                height.max(1),
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            )
        }
    }

    impl Drop for PlaybackWindow {
        fn drop(&mut self) {
            // SAFETY: the window was created by this value on this thread; destroying it twice is not possible.
            let _ = unsafe { DestroyWindow(self.window) };
        }
    }

    /// The media engine's notification sink, a COM object of its own: it only hands the event to [`Events`] and calls
    /// nothing on the engine. It is written out here because the `implement` macro of the `windows` crate needs the
    /// `windows-core` crate as a direct dependency, which Round E does not add (T-04-SC).
    #[repr(C)]
    struct NotifyObject {
        /// First field: a COM interface pointer points at it.
        vtable: *const IMFMediaEngineNotify_Vtbl,
        refs: AtomicU32,
        events: Arc<Events>,
    }

    static NOTIFY_VTABLE: IMFMediaEngineNotify_Vtbl = IMFMediaEngineNotify_Vtbl {
        base__: IUnknown_Vtbl {
            QueryInterface: notify_query_interface,
            AddRef: notify_add_ref,
            Release: notify_release,
        },
        EventNotify: notify_event,
    };

    // SAFETY (for the four functions below): Media Foundation calls them with the interface pointer this module handed it,
    // which is a live `NotifyObject` for as long as the reference count the calls keep is above zero.
    unsafe extern "system" fn notify_query_interface(
        this: *mut c_void,
        iid: *const GUID,
        interface: *mut *mut c_void,
    ) -> HRESULT {
        if iid.is_null() || interface.is_null() {
            return E_POINTER;
        }
        // SAFETY: both pointers were checked above and are valid for the call by the COM contract.
        let (iid, wanted) = unsafe { (&*iid, interface) };
        if *iid == IUnknown::IID || *iid == IMFMediaEngineNotify::IID {
            // SAFETY: `this` is a live `NotifyObject`; the new reference is the one the caller releases.
            unsafe {
                notify_add_ref(this);
                wanted.write(this);
            }
            S_OK
        } else {
            // SAFETY: `wanted` was checked above.
            unsafe { wanted.write(std::ptr::null_mut()) };
            E_NOINTERFACE
        }
    }

    unsafe extern "system" fn notify_add_ref(this: *mut c_void) -> u32 {
        // SAFETY: `this` is a live `NotifyObject` (see above).
        let object = unsafe { &*this.cast::<NotifyObject>() };
        object.refs.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn notify_release(this: *mut c_void) -> u32 {
        // SAFETY: `this` is a live `NotifyObject` (see above).
        let remaining = unsafe { &*this.cast::<NotifyObject>() }
            .refs
            .fetch_sub(1, Ordering::Release)
            - 1;
        if remaining == 0 {
            fence(Ordering::Acquire);
            // SAFETY: the last reference is gone, so nothing else uses the object; it was allocated by `new_notify`.
            drop(unsafe { Box::from_raw(this.cast::<NotifyObject>()) });
        }
        remaining
    }

    unsafe extern "system" fn notify_event(this: *mut c_void, event: u32, param1: usize, param2: u32) -> HRESULT {
        // SAFETY: `this` is a live `NotifyObject` (see above).
        let object = unsafe { &*this.cast::<NotifyObject>() };
        object.events.notify(event, param1, param2);
        S_OK
    }

    /// [`new_notify`] for the tests of this crate.
    #[cfg(test)]
    pub(super) fn new_notify_for_tests(events: &Arc<Events>) -> IMFMediaEngineNotify {
        new_notify(events)
    }

    /// A notification sink for `events`, with one reference owned by the returned interface.
    fn new_notify(events: &Arc<Events>) -> IMFMediaEngineNotify {
        let object = Box::new(NotifyObject {
            vtable: &raw const NOTIFY_VTABLE,
            refs: AtomicU32::new(1),
            events: Arc::clone(events),
        });
        // SAFETY: the object starts with the vtable pointer a COM interface needs and holds the one reference the
        // interface takes over; it frees itself when the last reference is released.
        unsafe { IMFMediaEngineNotify::from_raw(Box::into_raw(object).cast::<c_void>()) }
    }

    /// The media engine, shareable between threads.
    struct Media(IMFMediaEngine);

    // SAFETY: the media engine is a free-threaded object created in a multithreaded apartment that the worker thread keeps
    // alive until the engine was shut down; every method it has may be called from any thread.
    unsafe impl Send for Media {}
    // SAFETY: as above.
    unsafe impl Sync for Media {}

    /// What the worker thread needs to start the media engine.
    struct Request {
        window: u64,
        source: String,
        volume: f64,
        looping: bool,
        /// Whether the engine starts muted (the audio controller's mute at the time).
        muted: bool,
        /// Whether the engine plays at once; a media engine created again after a Heavy pause plays once it sought.
        autoplay: bool,
    }

    /// What the worker thread is asked to do besides keeping the apartment: the media engine is created and shut down on it.
    enum Command {
        /// Shuts the media engine down and lets go of it (a Heavy pause); answered when it is gone.
        Release(mpsc::SyncSender<()>),
        /// Creates a media engine again (a Heavy resume) and hands it over.
        Create(Request, mpsc::SyncSender<Result<Media, String>>),
    }

    /// The thread that owns the media engine's apartment. Dropping `commands` ends it.
    struct Worker {
        commands: mpsc::Sender<Command>,
        thread: JoinHandle<()>,
    }

    /// What the player changes after it started and must give again to a media engine it creates anew.
    #[derive(Debug)]
    struct Wanted {
        /// Whether this renderer plays the sound (the master); a follower's audio stream is deselected (D-02).
        audio_on: bool,
        /// Whether the audio controller mutes the page (a follower, a volume of 0): the stream is deselected as well, which
        /// is the only silence the audio probe can see (its stream peak does not follow the media engine's own mute).
        page_muted: bool,
        /// Whether the audio stream is deselected right now.
        audio_deselected: bool,
        /// Whether the video plays again from its start when it ends (Loop Mode).
        looping: bool,
        /// The file playing, for a media engine created anew.
        source: String,
        /// How the video fits the surface, and the surface's size in pixels.
        stretch: Stretch,
        surface: (u32, u32),
    }

    /// The Media Foundation media engine playing one file in a [`PlaybackWindow`].
    pub struct Player {
        media: RwLock<Option<Media>>,
        events: Arc<Events>,
        worker: Mutex<Option<Worker>>,
        wanted: Mutex<Wanted>,
        /// Whether what the metadata decides (the audio stream, the frame rate) was applied to the current media.
        settled: AtomicBool,
        /// The frame period in seconds as `f64` bits, 0 until Media Foundation reported the video's frame rate.
        frame_bits: AtomicU64,
        wraps: Mutex<Wraps>,
        /// How many ends of the media were dealt with by playing it again.
        handled_ends: AtomicU32,
        /// The latest position reading and when it was taken, to tell how far from its end the media was when it ended.
        sample: Mutex<Option<(f64, Instant)>>,
        /// The surface's child window the media engine renders into.
        window: u64,
        /// The position a Heavy pause stopped at while the media engine is released (D-044); held for the whole of a
        /// release, resume or load, so these never overlap.
        released: Mutex<Option<f64>>,
    }

    impl Player {
        /// Starts the media engine on a worker thread of its own, renders into `window` and plays `source` (the theme's
        /// verified local file), at `volume` (0..=100) and muted until the renderer is the one that plays the sound.
        ///
        /// # Errors
        /// When Media Foundation or the media engine cannot be started, or refuses the source at once.
        pub fn open(
            window: &PlaybackWindow,
            source: &Path,
            settings: &PlaybackSettings,
            surface: (u32, u32),
        ) -> Result<Self, EngineError> {
            let events = Arc::new(Events::default());
            let request = Request {
                window: window.handle(),
                source: source.display().to_string(),
                muted: true,
                autoplay: true,
                // The media engine's own volume stays at 1.0: the renderer's audio sessions carry the volume (measured).
                volume: 1.0,
                // The media engine never loops by itself: the player plays the file again when it ends (see `Player::settle`).
                looping: false,
            };
            let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<Media, String>>(1);
            let (command_tx, command_rx) = mpsc::channel::<Command>();
            let worker_events = Arc::clone(&events);
            let thread = thread::Builder::new()
                .name("mf-engine".to_owned())
                .spawn(move || run_worker(&worker_events, &request, &ready_tx, &command_rx))
                .map_err(|error| EngineError::Start {
                    reason: format!("the media engine thread could not be started: {error}"),
                })?;
            let media = match ready_rx.recv() {
                Ok(Ok(media)) => media,
                Ok(Err(reason)) => {
                    let _ = thread.join();
                    return Err(EngineError::Start { reason });
                }
                Err(_) => {
                    let _ = thread.join();
                    return Err(EngineError::Start {
                        reason: "the media engine thread ended before it started".to_owned(),
                    });
                }
            };
            Ok(Self {
                media: RwLock::new(Some(media)),
                events,
                worker: Mutex::new(Some(Worker {
                    commands: command_tx,
                    thread,
                })),
                wanted: Mutex::new(Wanted {
                    audio_on: false,
                    // The engine starts muted, like a follower.
                    page_muted: true,
                    audio_deselected: false,
                    looping: settings.looping,
                    source: source.display().to_string(),
                    stretch: settings.stretch,
                    surface,
                }),
                window: window.handle(),
                released: Mutex::new(None),
                handled_ends: AtomicU32::new(0),
                sample: Mutex::new(None),
                settled: AtomicBool::new(false),
                frame_bits: AtomicU64::new(0),
                wraps: Mutex::new(Wraps::default()),
            })
        }

        /// Runs `call` on the media engine; after [`Player::shutdown`] there is none and the answer is an error.
        fn with<T>(
            &self,
            what: &str,
            call: impl FnOnce(&IMFMediaEngine) -> windows::core::Result<T>,
        ) -> Result<T, EngineError> {
            let guard = self.media.read().unwrap_or_else(PoisonError::into_inner);
            let Some(media) = guard.as_ref() else {
                return Err(EngineError::Start {
                    reason: format!("{what}: the media engine is shut down"),
                });
            };
            call(&media.0).map_err(|error| EngineError::Start {
                reason: format!("{what}: {error}"),
            })
        }

        /// The notifications state the clock reads.
        #[must_use]
        pub fn events(&self) -> &Events {
            &self.events
        }

        /// Pauses or resumes.
        ///
        /// # Errors
        /// When Media Foundation refuses.
        pub fn set_paused(&self, paused: bool) -> Result<(), EngineError> {
            if self.released.lock().unwrap_or_else(PoisonError::into_inner).is_some() {
                // A released media engine is paused already; playing again is a resume, which creates it.
                return if paused { Ok(()) } else { self.resume() };
            }
            if paused {
                // SAFETY: the engine is alive while `with` runs the closure.
                self.with("pause", |media| unsafe { media.Pause() })
            } else {
                // SAFETY: as above.
                self.with("play", |media| unsafe { media.Play() })
            }
        }

        /// Mutes or unmutes the media engine's sound and, with it, deselects or selects its audio stream. Only this stream is
        /// muted; no Windows audio session ever is (D-045).
        ///
        /// # Errors
        /// When Media Foundation refuses.
        pub fn set_muted(&self, muted: bool) -> Result<(), EngineError> {
            self.wanted.lock().unwrap_or_else(PoisonError::into_inner).page_muted = muted;
            // SAFETY: the engine is alive while `with` runs the closure.
            let result = self.with("mute", |media| unsafe { media.SetMuted(muted) });
            if self.events.metadata() {
                self.select_audio_stream();
            }
            result
        }

        /// Sets whether the video plays again from its start when it ends. Turned on after the end it plays at once.
        ///
        /// # Errors
        /// When Media Foundation refuses the restart.
        pub fn set_loop(&self, looping: bool) -> Result<(), EngineError> {
            self.wanted.lock().unwrap_or_else(PoisonError::into_inner).looping = looping;
            if looping && self.replay_after_end()? {
                tracing::info!("loop turned on after the end, playing the video from its start");
            }
            Ok(())
        }

        /// Plays the file again from its start when it ended and Loop Mode is on. An end that came while Loop Mode was off
        /// stays waiting: turning Loop Mode on plays it. Media Foundation reports the end of a video without sound
        /// before the last frames were shown (measured: about a third of a second with the audio stream deselected, none
        /// with sound), so a replay waits for what the last position reading says is left, and renderers of one group wrap
        /// together (D-030).
        fn replay_after_end(&self) -> Result<bool, EngineError> {
            let ended = self.events.ended();
            if self.handled_ends.load(Ordering::SeqCst) == ended {
                return Ok(false);
            }
            if !self.wanted.lock().unwrap_or_else(PoisonError::into_inner).looping {
                return Ok(false);
            }
            let wait = self.time_left();
            if wait > Duration::ZERO {
                thread::sleep(wait);
            }
            self.handled_ends.store(ended, Ordering::SeqCst);
            self.wraps.lock().unwrap_or_else(PoisonError::into_inner).rebase();
            tracing::debug!(
                wait_ms = wait.as_millis() as u64,
                "playing the video again from its start"
            );
            // SAFETY: the engine is alive while `with` runs the closure.
            self.with("replay", |media| unsafe {
                media.SetCurrentTime(0.0)?;
                media.Play()
            })?;
            Ok(true)
        }

        /// How long the last position reading says the media still had to play when it ended (see [`replay_wait`]).
        fn time_left(&self) -> Duration {
            let Some((position, taken)) = *self.sample.lock().unwrap_or_else(PoisonError::into_inner) else {
                return Duration::ZERO;
            };
            let Some(duration) = self.duration_s() else {
                return Duration::ZERO;
            };
            replay_wait(position, taken.elapsed(), self.speed(), duration)
        }

        /// The playback position in seconds.
        #[must_use]
        pub fn position_s(&self) -> Option<f64> {
            // SAFETY: the engine is alive while `with` runs the closure.
            let position = self
                .with("position", |media| Ok(unsafe { media.GetCurrentTime() }))
                .ok()
                .filter(|position| position.is_finite())?;
            let duration = self.duration_s();
            *self.sample.lock().unwrap_or_else(PoisonError::into_inner) = Some((position, Instant::now()));
            self.wraps
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .sample(position, duration);
            Some(position)
        }

        /// How many times the video wrapped from its end to its start (a loop), counted from the sampled position.
        #[must_use]
        pub fn wraps(&self) -> u32 {
            self.wraps.lock().unwrap_or_else(PoisonError::into_inner).count()
        }

        /// One frame in seconds and whether the value is final: the video stream's frame rate once Media Foundation
        /// reported it, else the common 30 frames a second as an estimate.
        #[must_use]
        pub fn frame_period(&self) -> (f64, bool) {
            let known = f64::from_bits(self.frame_bits.load(Ordering::Acquire));
            if known > 0.0 {
                (known, true)
            } else {
                (1.0 / 30.0, false)
            }
        }

        /// Applies what the metadata of the source decides, once per media: the audio stream the role wants and the video's
        /// frame rate. The clock thread calls it on every turn, and it samples the position so a wrap is seen soon.
        pub fn settle(&self) {
            if self.events.metadata() && !self.settled.swap(true, Ordering::SeqCst) {
                self.select_audio_stream();
                self.read_frame_rate();
                if let Err(error) = self.apply_stretch() {
                    tracing::warn!(%error, "cannot fit the video to the surface");
                }
            }
            if let Err(error) = self.replay_after_end() {
                tracing::warn!(%error, "cannot play the video again from its start");
            }
            let _ = self.position_s();
        }

        /// Takes on the role: the master selects the audio stream, a follower deselects it, so it opens no audio at all
        /// (D-02). The mute is the audio controller's, not the role's, so a master at volume 0 stays silent: the stream is
        /// selected only for a master that is not muted. It is selected as soon as the metadata names it; a failure is
        /// logged and the mute alone keeps the follower silent.
        pub fn set_audio(&self, on: bool) {
            self.wanted.lock().unwrap_or_else(PoisonError::into_inner).audio_on = on;
            if self.events.metadata() {
                self.select_audio_stream();
            }
        }

        /// Selects or deselects the audio stream as `audio_on` wants it; a failure is logged and the mute stays.
        fn select_audio_stream(&self) {
            let mut wanted = self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
            let deselect = !(wanted.audio_on && !wanted.page_muted);
            if deselect == wanted.audio_deselected {
                return;
            }
            let done = self.with("audio stream", |media| {
                let engine: IMFMediaEngineEx = media.cast()?;
                // SAFETY: the engine is alive while `with` runs the closure.
                let streams = unsafe { engine.GetNumberOfStreams() }?;
                for index in 0..streams {
                    // SAFETY: as above; the value is cleared when it drops.
                    let Ok(kind) = (unsafe { engine.GetStreamAttribute(index, &MF_MT_MAJOR_TYPE) }) else {
                        continue;
                    };
                    // SAFETY: `kind` is a live value.
                    if unsafe { PropVariantToGUID(&kind) }.ok() == Some(MFMediaType_Audio) {
                        // SAFETY: as above.
                        unsafe {
                            engine.SetStreamSelection(index, !deselect)?;
                            engine.ApplyStreamSelections()?;
                        }
                        tracing::info!(index, selected = !deselect, "audio stream selection");
                        return Ok(true);
                    }
                }
                Ok(false)
            });
            match done {
                Ok(true) => wanted.audio_deselected = deselect,
                Ok(false) => {
                    // A video without sound has nothing to select.
                    wanted.audio_deselected = deselect;
                }
                Err(error) => tracing::warn!(%error, "cannot change the audio stream selection, the mute stays"),
            }
        }

        /// Reads the video stream's frame rate, so the follower knows how long one frame is.
        fn read_frame_rate(&self) {
            let rate = self.with("frame rate", |media| {
                let engine: IMFMediaEngineEx = media.cast()?;
                // SAFETY: the engine is alive while `with` runs the closure.
                let streams = unsafe { engine.GetNumberOfStreams() }?;
                for index in 0..streams {
                    // SAFETY: as above.
                    let Ok(kind) = (unsafe { engine.GetStreamAttribute(index, &MF_MT_MAJOR_TYPE) }) else {
                        continue;
                    };
                    // SAFETY: `kind` is a live value.
                    if unsafe { PropVariantToGUID(&kind) }.ok() != Some(MFMediaType_Video) {
                        continue;
                    }
                    // SAFETY: as above.
                    let packed = unsafe { engine.GetStreamAttribute(index, &MF_MT_FRAME_RATE) }?;
                    // SAFETY: `packed` is a live value.
                    return unsafe { PropVariantToUInt64(&packed) };
                }
                Err(windows::core::Error::from(E_POINTER))
            });
            match rate.ok().and_then(frame_period_of) {
                Some(period) => {
                    self.frame_bits.store(period.to_bits(), Ordering::Release);
                    tracing::info!(frame_ms = period * 1000.0, "video frame rate");
                }
                None => {
                    tracing::info!("media foundation reports no frame rate, the follower assumes 30 frames a second")
                }
            }
        }

        /// The length of the file in seconds, when known.
        #[must_use]
        pub fn duration_s(&self) -> Option<f64> {
            // SAFETY: the engine is alive while `with` runs the closure.
            self.with("duration", |media| Ok(unsafe { media.GetDuration() }))
                .ok()
                .filter(|duration| duration.is_finite() && *duration > 0.0)
        }

        /// The playback speed.
        #[must_use]
        pub fn speed(&self) -> f64 {
            // SAFETY: the engine is alive while `with` runs the closure.
            self.with("speed", |media| Ok(unsafe { media.GetPlaybackRate() }))
                .ok()
                .filter(|speed| speed.is_finite() && *speed > 0.0)
                .unwrap_or(1.0)
        }

        /// Sets the playback speed.
        ///
        /// # Errors
        /// When Media Foundation refuses.
        pub fn set_speed(&self, speed: f64) -> Result<(), EngineError> {
            // SAFETY: the engine is alive while `with` runs the closure.
            self.with("speed", |media| unsafe { media.SetPlaybackRate(speed) })
        }

        /// Jumps to `position_s` seconds.
        ///
        /// # Errors
        /// When Media Foundation refuses.
        pub fn seek(&self, position_s: f64) -> Result<(), EngineError> {
            // SAFETY: the engine is alive while `with` runs the closure.
            self.with("seek", |media| unsafe { media.SetCurrentTime(position_s) })
        }

        /// Whether playback is paused.
        #[must_use]
        pub fn is_paused(&self) -> bool {
            // SAFETY: the engine is alive while `with` runs the closure.
            self.with("paused", |media| Ok(unsafe { media.IsPaused() }.as_bool()))
                .unwrap_or(true)
        }

        /// How the video fits the surface (DESK-05): remembered, and put on the media engine as soon as it knows the video's
        /// size.
        ///
        /// # Errors
        /// When Media Foundation refuses the video stream's rectangles.
        pub fn set_stretch(&self, stretch: Stretch) -> Result<(), EngineError> {
            self.wanted.lock().unwrap_or_else(PoisonError::into_inner).stretch = stretch;
            self.apply_stretch_if_known()
        }

        /// The surface's new size in pixels: the video's destination follows it (DESK-05).
        pub fn set_surface(&self, surface: (u32, u32)) {
            self.wanted.lock().unwrap_or_else(PoisonError::into_inner).surface = surface;
            if let Err(error) = self.apply_stretch_if_known() {
                tracing::warn!(%error, "cannot fit the video to the new surface size");
            }
        }

        /// Puts the stretch on the media engine when there is one and it knows the video's size.
        fn apply_stretch_if_known(&self) -> Result<(), EngineError> {
            if !self.events.metadata() || self.media.read().unwrap_or_else(PoisonError::into_inner).is_none() {
                return Ok(());
            }
            self.apply_stretch()
        }

        /// Puts the video where the stretch mode wants it (`video_placement`, from the shared `sucrose_engine::fit`): the
        /// media engine gets the part of the video and draws it over its whole window (`UpdateVideoStream` from 0,0), and
        /// the window is moved to the destination; the black surface shows around it.
        fn apply_stretch(&self) -> Result<(), EngineError> {
            let (stretch, surface) = {
                let wanted = self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
                (wanted.stretch, wanted.surface)
            };
            self.with("stretch", |media| {
                let engine: IMFMediaEngineEx = media.cast()?;
                let (mut width, mut height) = (0_u32, 0_u32);
                // SAFETY: the out pointers are valid for the call and the engine is alive while `with` runs it.
                unsafe { media.GetNativeVideoSize(Some(&raw mut width), Some(&raw mut height)) }?;
                if width == 0 || height == 0 {
                    // Audio only, or the size is not known yet: nothing to fit.
                    return Ok(());
                }
                let placement = video_placement(stretch, (width, height), surface);
                let source = MFVideoNormalizedRect {
                    left: placement.source[0],
                    top: placement.source[1],
                    right: placement.source[2],
                    bottom: placement.source[3],
                };
                let (x, y, window_w, window_h) = placement.window;
                let destination = RECT {
                    left: 0,
                    top: 0,
                    right: window_w.max(1),
                    bottom: window_h.max(1),
                };
                let border = MFARGB {
                    rgbBlue: 0,
                    rgbGreen: 0,
                    rgbRed: 0,
                    rgbAlpha: 255,
                };
                tracing::info!(
                    ?stretch,
                    native = format_args!("{width}x{height}"),
                    source = ?placement.source,
                    window = ?[x, y, window_w, window_h],
                    "video fitted"
                );
                // SAFETY: the three values live for the call.
                unsafe {
                    engine.UpdateVideoStream(
                        Some(&raw const source),
                        Some(&raw const destination),
                        Some(&raw const border),
                    )
                }?;
                place_window(self.window, placement.window)
            })
        }

        /// What a media engine that is new, or has a new source, starts without: no metadata, first frame or failure, the
        /// audio stream selected, no frame rate, no last position and no wrap.
        fn begin_media(&self) {
            self.events.reset_media();
            self.settled.store(false, Ordering::SeqCst);
            self.frame_bits.store(0, Ordering::Release);
            self.wanted
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .audio_deselected = false;
            self.wraps.lock().unwrap_or_else(PoisonError::into_inner).rebase();
            *self.sample.lock().unwrap_or_else(PoisonError::into_inner) = None;
            self.handled_ends.store(self.events.ended(), Ordering::SeqCst);
        }

        /// The Heavy step of a pause (D-044): remembers the position, shuts the media engine down and lets go of it, so the
        /// decoder and the video output are freed. The window stays; the held frame covers it. Does nothing when it is
        /// released already.
        ///
        /// # Errors
        /// When the media engine's thread is gone.
        pub fn release(&self) -> Result<(), EngineError> {
            let mut released = self.released.lock().unwrap_or_else(PoisonError::into_inner);
            if released.is_some() {
                return Ok(());
            }
            // SAFETY: the engine is alive while `with` runs the closure.
            let position = self
                .with("position", |media| Ok(unsafe { media.GetCurrentTime() }))
                .ok()
                .filter(|position| position.is_finite())
                .unwrap_or(0.0);
            // The handle goes first: a COM object is released where its apartment still is.
            self.media.write().unwrap_or_else(PoisonError::into_inner).take();
            let (reply_tx, reply_rx) = mpsc::sync_channel::<()>(1);
            self.send(Command::Release(reply_tx))?;
            let _ = reply_rx.recv();
            *released = Some(position);
            tracing::info!(position, "heavy pause");
            Ok(())
        }

        /// The resume of a Heavy pause: creates the media engine again with the same source and settings, seeks to the
        /// position it stopped at and plays; `has_started` is false until its first frame, the held frame stays until then.
        /// A media engine that is not released is played again.
        ///
        /// # Errors
        /// When the media engine cannot be created again; the clock thread then reports a failed start.
        pub fn resume(&self) -> Result<(), EngineError> {
            let mut released = self.released.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(position) = *released else {
                // SAFETY: the engine is alive while `with` runs the closure.
                return self.with("play", |media| unsafe { media.Play() });
            };
            self.create_again(position)?;
            *released = None;
            tracing::info!(position, "heavy resume");
            Ok(())
        }

        /// Creates the media engine anew for the wanted source and plays it from `position`.
        fn create_again(&self, position: f64) -> Result<(), EngineError> {
            const METADATA_WAIT: Duration = Duration::from_secs(3);
            let request = {
                let wanted = self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
                Request {
                    window: self.window,
                    source: wanted.source.clone(),
                    volume: 1.0,
                    looping: false,
                    muted: wanted.page_muted,
                    autoplay: false,
                }
            };
            self.begin_media();
            let (reply_tx, reply_rx) = mpsc::sync_channel::<Result<Media, String>>(1);
            let failed = |reason: String| {
                // The clock thread reports it like a failed start: the restart budget takes over.
                self.events.fail(reason.clone());
                EngineError::Start { reason }
            };
            self.send(Command::Create(request, reply_tx))
                .map_err(|error| failed(error.to_string()))?;
            let media = match reply_rx.recv() {
                Ok(Ok(media)) => media,
                Ok(Err(reason)) => return Err(failed(reason)),
                Err(_) => return Err(failed("the media engine thread ended".to_owned())),
            };
            *self.media.write().unwrap_or_else(PoisonError::into_inner) = Some(media);
            if !self.events.wait_metadata(METADATA_WAIT) {
                if let Some(reason) = self.events.failure() {
                    return Err(EngineError::Start { reason });
                }
                tracing::warn!("the video's metadata did not arrive after the resume, playing from where it is");
            }
            self.settle();
            // SAFETY: the engine is alive while `with` runs the closure.
            self.with("resume", |media| unsafe {
                if position > 0.0 {
                    media.SetCurrentTime(position)?;
                }
                media.Play()
            })
        }

        /// Plays another file in the same media engine, or in a new one when the engine is released (D-26): the file is
        /// the theme's verified local file.
        ///
        /// # Errors
        /// When Media Foundation refuses the source.
        pub fn load(&self, source: &Path, settings: &PlaybackSettings) -> Result<(), EngineError> {
            let mut released = self.released.lock().unwrap_or_else(PoisonError::into_inner);
            {
                let mut wanted = self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
                wanted.source = source.display().to_string();
                wanted.stretch = settings.stretch;
                wanted.looping = settings.looping;
            }
            if released.is_some() {
                self.create_again(0.0)?;
                *released = None;
                return Ok(());
            }
            let text = source.display().to_string();
            self.begin_media();
            // SAFETY: the engine is alive while `with` runs the closure.
            self.with("source", |media| unsafe {
                media.SetSource(&BSTR::from(text.as_str()))?;
                media.Play()
            })
        }

        /// Asks the worker thread to do something.
        fn send(&self, command: Command) -> Result<(), EngineError> {
            let worker = self.worker.lock().unwrap_or_else(PoisonError::into_inner);
            worker
                .as_ref()
                .and_then(|worker| worker.commands.send(command).ok())
                .ok_or_else(|| EngineError::Start {
                    reason: "the media engine thread is gone".to_owned(),
                })
        }

        /// Shuts the media engine down and ends its worker thread; the window may be destroyed after this. Asking twice
        /// does nothing.
        pub fn shutdown(&self) {
            // This handle goes first, while the worker still keeps the apartment and Media Foundation alive: a COM object is
            // released where its apartment is, never after the apartment is gone.
            self.media.write().unwrap_or_else(PoisonError::into_inner).take();
            let worker = self.worker.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(worker) = worker {
                drop(worker.commands);
                if worker.thread.join().is_err() {
                    tracing::warn!("the media engine thread panicked");
                }
            }
        }
    }

    impl Drop for Player {
        fn drop(&mut self) {
            self.shutdown();
        }
    }

    /// The worker thread: joins a multithreaded apartment, starts Media Foundation, creates and configures the engine,
    /// reports it, then serves the commands to release and create the engine again until the player drops its sender, and
    /// shuts everything down on this same thread.
    fn run_worker(
        events: &Arc<Events>,
        request: &Request,
        ready: &mpsc::SyncSender<Result<Media, String>>,
        commands: &mpsc::Receiver<Command>,
    ) {
        // SAFETY: called once on this thread, which ends with the apartment.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if com.is_err() {
            let _ = ready.send(Err(format!("COM could not be started: {com:?}")));
            return;
        }
        // SAFETY: Media Foundation is started once per use and shut down below on this thread.
        if let Err(error) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) } {
            let _ = ready.send(Err(format!("Media Foundation could not be started: {error}")));
            return;
        }
        match create(events, request) {
            Ok(first) => {
                let mut engine = Some(first);
                if let Some(first) = &engine
                    && ready.send(Ok(Media(first.clone()))).is_ok()
                {
                    // The player dropping its command sender is the signal to end.
                    while let Ok(command) = commands.recv() {
                        match command {
                            Command::Release(reply) => {
                                shut_down(engine.take());
                                let _ = reply.send(());
                            }
                            Command::Create(again, reply) => {
                                shut_down(engine.take());
                                match create(events, &again) {
                                    Ok(created) => {
                                        let handed = reply.send(Ok(Media(created.clone()))).is_ok();
                                        engine = Some(created);
                                        if !handed {
                                            break;
                                        }
                                    }
                                    Err(error) => {
                                        let _ = reply
                                            .send(Err(format!("the media engine could not be created again: {error}")));
                                    }
                                }
                            }
                        }
                    }
                }
                shut_down(engine);
            }
            Err(error) => {
                let _ = ready.send(Err(format!("the media engine could not be started: {error}")));
            }
        }
        // SAFETY: balances the MFStartup above.
        if let Err(error) = unsafe { MFShutdown() } {
            tracing::warn!(%error, "Media Foundation did not shut down cleanly");
        }
    }

    /// Shuts a media engine down and lets go of it; nothing is called on it afterwards.
    fn shut_down(engine: Option<IMFMediaEngine>) {
        if let Some(engine) = engine {
            // SAFETY: the engine is alive; Shutdown is the last call made on it.
            if let Err(error) = unsafe { engine.Shutdown() } {
                tracing::warn!(%error, "the media engine did not shut down cleanly");
            }
        }
    }

    /// Creates the media engine rendering into the request's window and starts the source.
    fn create(events: &Arc<Events>, request: &Request) -> windows::core::Result<IMFMediaEngine> {
        // SAFETY: the class factory is created in this thread's multithreaded apartment.
        let factory: IMFMediaEngineClassFactory =
            unsafe { CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER) }?;
        let mut attributes = None;
        // SAFETY: `attributes` is a valid out pointer for the call.
        unsafe { MFCreateAttributes(&mut attributes, 2) }?;
        let attributes = attributes.ok_or_else(|| windows::core::Error::from(E_POINTER))?;
        let notify = new_notify(events);
        // SAFETY: the keys are the documented ones and live for the call; the window value is the surface's child, which
        // outlives the engine.
        unsafe {
            attributes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
            attributes.SetUINT64(&MF_MEDIA_ENGINE_PLAYBACK_HWND, request.window)?;
        }
        // SAFETY: `attributes` holds the callback and the window.
        let engine = unsafe { factory.CreateInstance(0, &attributes) }?;
        // SAFETY: the engine was just created and is used by this thread only until it is reported.
        unsafe {
            // The renderer starts as a follower: it plays sound once the service names it the master.
            engine.SetMuted(request.muted)?;
            engine.SetVolume(request.volume)?;
            engine.SetLoop(request.looping)?;
            engine.SetSource(&BSTR::from(request.source.as_str()))?;
            if request.autoplay {
                engine.Play()?;
            }
        }
        Ok(engine)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_codec_windows_has_no_decoder_for_gets_the_store_or_mpv_hint() {
        for (code, hresult) in [
            (ERR_SRC_NOT_SUPPORTED, 0),
            (3, 0xC00D_5212),
            (0, 0xC00D_36C4),
            (1, 0xC00D_3E98),
        ] {
            let reason = codec_failure(code, hresult);

            assert!(reason.contains("Microsoft Store"), "{reason}");
            assert!(reason.contains("mpv"), "{reason}");
        }
    }

    #[test]
    fn another_codec_error_keeps_the_code_and_the_hresult() {
        let reason = codec_failure(3, 0x8000_4005);

        assert!(reason.contains("error 3"), "{reason}");
        assert!(reason.contains("0x80004005"), "{reason}");
        assert!(!reason.contains("Store"), "{reason}");
    }

    #[test]
    fn a_codec_error_before_the_first_frame_is_a_start_failure_and_one_after_it_is_not() {
        let events = Events::default();
        events.notify(EVENT_ERROR, 4, 0);
        assert_eq!(
            events.failure().as_deref().map(|reason| reason.contains("mpv")),
            Some(true)
        );

        let events = Events::default();
        events.notify(EVENT_FIRST_FRAME_READY, 0, 0);
        events.notify(EVENT_ERROR, 3, 0x8000_4005);
        assert!(events.has_started());
        assert_eq!(events.failure(), None);
    }

    #[test]
    fn the_first_frame_and_the_end_of_the_media_are_counted_and_wake_the_clock() {
        let events = Events::default();
        assert!(!events.wait(Duration::from_millis(1)));

        events.notify(EVENT_FIRST_FRAME_READY, 0, 0);
        events.notify(EVENT_ENDED, 0, 0);

        assert!(events.has_started());
        assert_eq!(events.ended(), 1);
        assert!(events.wait(Duration::from_millis(1)));
        assert!(!events.wait(Duration::from_millis(1)));
    }

    #[cfg(windows)]
    #[test]
    fn the_notification_sink_forwards_events_answers_queries_and_frees_itself() {
        use std::sync::Arc;

        use windows::core::{IUnknown, Interface};

        let events = Arc::new(Events::default());
        let notify = imp::new_notify_for_tests(&events);

        // SAFETY: the interface is alive; EventNotify only reaches the shared state.
        unsafe { notify.EventNotify(EVENT_FIRST_FRAME_READY, 0, 0) }.expect("the sink accepts an event");
        assert!(events.has_started());
        let unknown: IUnknown = notify.cast().expect("the sink answers IUnknown");
        assert_eq!(
            Arc::strong_count(&events),
            2,
            "one reference in the test and one in the sink"
        );
        drop(unknown);
        assert_eq!(
            Arc::strong_count(&events),
            2,
            "a released query reference keeps the sink"
        );
        drop(notify);
        assert_eq!(Arc::strong_count(&events), 1, "the last release frees the sink");
    }

    #[test]
    fn the_metadata_is_known_after_its_event_and_forgotten_for_a_new_media() {
        let events = Events::default();
        assert!(!events.metadata());
        assert!(!events.wait_metadata(Duration::from_millis(1)));

        events.notify(EVENT_LOADED_METADATA, 0, 0);
        events.notify(EVENT_FIRST_FRAME_READY, 0, 0);
        assert!(events.metadata());
        assert!(events.wait_metadata(Duration::from_millis(1)));

        events.notify(EVENT_ENDED, 0, 0);
        events.reset_media();
        assert!(!events.metadata() && !events.has_started());
        assert_eq!(events.ended(), 1, "the count of ends goes on");
    }

    #[test]
    fn a_media_engine_that_could_not_be_brought_back_is_a_start_failure() {
        let events = Events::default();
        events.fail("could not create".to_owned());

        assert_eq!(events.failure().as_deref(), Some("could not create"));
        assert!(events.wait(Duration::from_millis(1)), "the clock thread is woken");
        assert!(!events.wait_metadata(Duration::from_millis(1)));
    }

    #[test]
    fn a_jump_back_by_more_than_half_the_duration_is_a_wrap() {
        let mut wraps = Wraps::default();
        assert_eq!(wraps.sample(0.0, Some(6.0)), 0);
        assert_eq!(wraps.sample(2.5, Some(6.0)), 0);
        assert_eq!(wraps.sample(5.9, Some(6.0)), 0);
        assert_eq!(wraps.sample(0.4, Some(6.0)), 1, "the video came round");
        assert_eq!(wraps.sample(3.0, Some(6.0)), 1);
        assert_eq!(
            wraps.sample(2.0, Some(6.0)),
            1,
            "a small step back is a seek, not a wrap"
        );
        assert_eq!(wraps.sample(5.5, Some(6.0)), 1);
        assert_eq!(wraps.sample(0.1, Some(6.0)), 2);
        assert_eq!(wraps.count(), 2);
    }

    #[test]
    fn a_new_source_or_our_own_seek_is_not_a_wrap_and_no_duration_counts_nothing() {
        let mut wraps = Wraps::default();
        wraps.sample(5.0, Some(6.0));
        wraps.rebase();
        assert_eq!(wraps.sample(0.0, Some(6.0)), 0);

        assert_eq!(wraps.sample(5.0, None), 0);
        assert_eq!(wraps.sample(0.0, None), 0);
    }

    #[test]
    fn the_frame_rate_is_a_ratio_of_two_halves() {
        let rate = |numerator: u64, denominator: u64| (numerator << 32) | denominator;

        assert_eq!(frame_period_of(rate(30, 1)), Some(1.0 / 30.0));
        let ntsc = frame_period_of(rate(30_000, 1001)).expect("29.97 fps");
        assert!((ntsc - 1001.0 / 30_000.0).abs() < 1e-12, "{ntsc}");
        assert_eq!(frame_period_of(rate(0, 1)), None);
        assert_eq!(frame_period_of(rate(30, 0)), None);
        assert_eq!(frame_period_of(0), None);
    }

    #[test]
    fn a_replay_waits_for_what_the_last_reading_says_was_left_but_never_long() {
        let ms = Duration::from_millis;

        // 5.62 s read 52 ms ago at normal speed: 5.672 s now, 0.328 s of a 6 s video were left.
        let wait = replay_wait(5.62, ms(52), 1.0, 6.0);
        assert!((wait.as_secs_f64() - 0.328).abs() < 1e-9, "{wait:?}");
        // Past the end already (the master with sound): nothing to wait for.
        assert_eq!(replay_wait(6.0, ms(75), 1.0, 6.0), Duration::ZERO);
        // At half speed the same media time takes twice as long.
        let slow = replay_wait(5.62, ms(52), 0.5, 6.0);
        assert!(
            (slow.as_secs_f64() - 0.5).abs() < 1e-9,
            "never more than half a second: {slow:?}"
        );
        // A reading too old to say anything, and values that make no sense.
        assert_eq!(replay_wait(1.0, ms(900), 1.0, 6.0), Duration::ZERO);
        assert_eq!(replay_wait(5.0, ms(10), 0.0, 6.0), Duration::ZERO);
        assert_eq!(replay_wait(5.0, ms(10), 1.0, f64::NAN), Duration::ZERO);
    }

    #[test]
    fn a_square_video_on_a_wide_surface_is_placed_like_the_gif_renderer_does() {
        const NATIVE: (u32, u32) = (720, 720);
        const SURFACE: (u32, u32) = (1920, 1080);
        let placed = |stretch| {
            let placement = video_placement(stretch, NATIVE, SURFACE);
            (placement.source, placement.window)
        };

        // None: the whole video at 1:1 in a window in the centre (it was drawn at the top-left of a full-surface window:
        // the media engine drops the destination's offset).
        assert_eq!(placed(Stretch::None), ([0.0, 0.0, 1.0, 1.0], (600, 180, 720, 720)));
        // Uniform: the whole video in a centred window, bars left and right (it was drawn on the left).
        assert_eq!(placed(Stretch::Uniform), ([0.0, 0.0, 1.0, 1.0], (420, 0, 1080, 1080)));
        // UniformToFill: the surface is covered, the video is cropped above and below.
        assert_eq!(
            placed(Stretch::UniformToFill),
            ([0.0, 0.21875, 1.0, 0.78125], (0, 0, 1920, 1080))
        );
        // Fill: the whole video over the whole surface; the media engine keeps its aspect ratio there.
        assert_eq!(placed(Stretch::Fill), ([0.0, 0.0, 1.0, 1.0], (0, 0, 1920, 1080)));
    }

    #[test]
    fn a_video_larger_than_the_surface_is_cropped_to_its_centre_for_none() {
        let placement = video_placement(Stretch::None, (3840, 2160), (1920, 1080));

        assert_eq!(placement.source, [0.25, 0.25, 0.75, 0.75]);
        assert_eq!(placement.window, (0, 0, 1920, 1080));
    }

    #[test]
    fn the_window_is_the_fit_destination_and_has_the_aspect_ratio_of_the_part_shown_in_it() {
        for stretch in Stretch::ALL {
            for native in [
                (1, 1),
                (100, 30),
                (30, 100),
                (640, 360),
                (720, 720),
                (3840, 2160),
                (1080, 1920),
            ] {
                for surface in [(1920, 1080), (1080, 1920), (3840, 1080), (1920, 1032)] {
                    let placement = video_placement(*stretch, native, surface);
                    assert_eq!(
                        placement.window,
                        pixels(fit(*stretch, native, surface).0),
                        "{stretch:?} {native:?} {surface:?}"
                    );
                    if *stretch == Stretch::Fill {
                        continue;
                    }
                    // The media engine keeps the part's aspect ratio: the window has it to within a pixel, so the part
                    // covers the window and no bar is drawn inside it.
                    let [left, top, right, bottom] = placement.source;
                    let part = ((right - left) * native.0 as f32, (bottom - top) * native.1 as f32);
                    let (_, _, width, height) = placement.window;
                    let across = height as f32 * part.0 / part.1;
                    assert!(
                        (across - width as f32).abs() <= 1.0 + part.0 / part.1,
                        "{stretch:?} {native:?} {surface:?}: {placement:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_notification_the_clock_does_not_care_about_wakes_nothing() {
        let events = Events::default();

        events.notify(1013, 0, 0);

        assert!(!events.wait(Duration::from_millis(1)));
    }
}
