//! The Media Foundation media engine behind the built-in video player: what its notifications mean ([`Events`], pure and
//! the same on every OS), the reason a format Windows cannot decode is given ([`codec_failure`]) and, on Windows, the
//! engine itself ([`Player`]) with the child window it plays in ([`PlaybackWindow`]).

use std::{
    sync::{Condvar, Mutex, PoisonError},
    time::Duration,
};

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
            EVENT_SEEKED | EVENT_LOADED_METADATA | EVENT_PLAY | EVENT_PAUSE => {}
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

#[cfg(windows)]
pub use imp::{PlaybackWindow, Player};

#[cfg(windows)]
mod imp {
    use std::{
        ffi::c_void,
        path::Path,
        sync::{
            Arc, PoisonError, RwLock,
            atomic::{AtomicU32, Ordering, fence},
            mpsc,
        },
        thread::{self, JoinHandle},
    };

    use sucrose_engine::engine::EngineError;
    use windows::{
        Win32::{
            Foundation::{E_NOINTERFACE, E_POINTER, HINSTANCE, HWND, LPARAM, LRESULT, S_OK, WPARAM},
            Media::MediaFoundation::{
                CLSID_MFMediaEngineClassFactory, IMFMediaEngine, IMFMediaEngineClassFactory, IMFMediaEngineNotify,
                IMFMediaEngineNotify_Vtbl, MF_MEDIA_ENGINE_CALLBACK, MF_MEDIA_ENGINE_PLAYBACK_HWND, MF_VERSION,
                MFCreateAttributes, MFSTARTUP_FULL, MFShutdown, MFStartup,
            },
            System::{
                Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
                LibraryLoader::GetModuleHandleW,
            },
            UI::WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, SWP_NOACTIVATE, SWP_NOZORDER,
                SetWindowPos, WM_NCHITTEST, WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE,
                WS_VISIBLE,
            },
        },
        core::{BSTR, GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, w},
    };

    use super::Events;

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

        /// Gives the window the surface's new size.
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
    }

    /// The thread that owns the media engine's apartment.
    struct Worker {
        stop: mpsc::Sender<()>,
        thread: JoinHandle<()>,
    }

    /// The Media Foundation media engine playing one file in a [`PlaybackWindow`].
    pub struct Player {
        media: RwLock<Option<Media>>,
        events: Arc<Events>,
        worker: std::sync::Mutex<Option<Worker>>,
    }

    impl Player {
        /// Starts the media engine on a worker thread of its own, renders into `window` and plays `source` (the theme's
        /// verified local file), at `volume` (0..=100) and muted until the renderer is the one that plays the sound.
        ///
        /// # Errors
        /// When Media Foundation or the media engine cannot be started, or refuses the source at once.
        pub fn open(window: &PlaybackWindow, source: &Path, volume: u8, looping: bool) -> Result<Self, EngineError> {
            let events = Arc::new(Events::default());
            let request = Request {
                window: window.handle(),
                source: source.display().to_string(),
                volume: f64::from(volume.min(100)) / 100.0,
                looping,
            };
            let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<Media, String>>(1);
            let (stop_tx, stop_rx) = mpsc::channel::<()>();
            let worker_events = Arc::clone(&events);
            let thread = thread::Builder::new()
                .name("mf-engine".to_owned())
                .spawn(move || run_worker(&worker_events, &request, &ready_tx, &stop_rx))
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
                worker: std::sync::Mutex::new(Some(Worker { stop: stop_tx, thread })),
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
            if paused {
                // SAFETY: the engine is alive while `with` runs the closure.
                self.with("pause", |media| unsafe { media.Pause() })
            } else {
                // SAFETY: as above.
                self.with("play", |media| unsafe { media.Play() })
            }
        }

        /// Sets the volume, 0..=100.
        ///
        /// # Errors
        /// When Media Foundation refuses.
        pub fn set_volume(&self, volume: u8) -> Result<(), EngineError> {
            let level = f64::from(volume.min(100)) / 100.0;
            // SAFETY: the engine is alive while `with` runs the closure.
            self.with("volume", |media| unsafe { media.SetVolume(level) })
        }

        /// Mutes or unmutes the sound.
        ///
        /// # Errors
        /// When Media Foundation refuses.
        pub fn set_muted(&self, muted: bool) -> Result<(), EngineError> {
            // SAFETY: the engine is alive while `with` runs the closure.
            self.with("mute", |media| unsafe { media.SetMuted(muted) })
        }

        /// Sets whether the video loops.
        ///
        /// # Errors
        /// When Media Foundation refuses.
        pub fn set_loop(&self, looping: bool) -> Result<(), EngineError> {
            // SAFETY: the engine is alive while `with` runs the closure.
            self.with("loop", |media| unsafe { media.SetLoop(looping) })
        }

        /// The playback position in seconds.
        #[must_use]
        pub fn position_s(&self) -> Option<f64> {
            // SAFETY: the engine is alive while `with` runs the closure.
            self.with("position", |media| Ok(unsafe { media.GetCurrentTime() }))
                .ok()
                .filter(|position| position.is_finite())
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

        /// Shuts the media engine down and ends its worker thread; the window may be destroyed after this. Asking twice
        /// does nothing.
        pub fn shutdown(&self) {
            // This handle goes first, while the worker still keeps the apartment and Media Foundation alive: a COM object is
            // released where its apartment is, never after the apartment is gone.
            self.media.write().unwrap_or_else(PoisonError::into_inner).take();
            let worker = self.worker.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(worker) = worker {
                drop(worker.stop);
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
    /// reports it, then waits for the stop signal and shuts everything down on this same thread.
    fn run_worker(
        events: &Arc<Events>,
        request: &Request,
        ready: &mpsc::SyncSender<Result<Media, String>>,
        stop: &mpsc::Receiver<()>,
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
            Ok(engine) => {
                if ready.send(Ok(Media(engine.clone()))).is_ok() {
                    // The player dropping its stop sender is the signal.
                    let _ = stop.recv();
                }
                // SAFETY: the engine is alive; Shutdown is the last call made on it.
                if let Err(error) = unsafe { engine.Shutdown() } {
                    tracing::warn!(%error, "the media engine did not shut down cleanly");
                }
                drop(engine);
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
            engine.SetMuted(true)?;
            engine.SetVolume(request.volume)?;
            engine.SetLoop(request.looping)?;
            engine.SetSource(&BSTR::from(request.source.as_str()))?;
            engine.Play()?;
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
    fn a_notification_the_clock_does_not_care_about_wakes_nothing() {
        let events = Events::default();

        events.notify(1013, 0, 0);

        assert!(!events.wait(Duration::from_millis(1)));
    }
}
