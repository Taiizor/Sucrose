//! The libVLC player: the instance, the media and the player embedded in the surface window, the event channel and the
//! state the clock reads. It is what [`VlcEngine`](crate::engine::VlcEngine) drives through the engine traits.
//!
//! libVLC calls its event callbacks on its own threads and deadlocks when a callback calls back into the player
//! (T-04-159), so a callback only sets flags and wakes the clock thread through a channel; every libVLC call is made from
//! the renderer's own threads. The commands (pause, loop, stretch, a new source) go through one lock, the clock reads
//! do not take it.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    path::Path,
    ptr,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use sucrose_core::settings::Stretch;
use sucrose_engine::{engine::EngineError, sync::frame_period};
use sucrose_ipc::protocol::PlaybackSettings;

use crate::{
    loader::Vlc,
    options::{instance_args, media_options, stretch_args, wrapped},
    properties::Adjust,
    sys,
};

/// Everything a libVLC event callback and the clock thread share.
struct Shared {
    /// Set once the first picture of the current media is on the surface.
    started: AtomicBool,
    /// Set when libVLC reports an error; read as a start failure while the first picture has not come.
    failed: AtomicBool,
    /// Set when the media ran to its end without looping.
    ended: AtomicBool,
    /// Set while a seek to a saved position is pending: the first picture is announced only after it, so the held frame
    /// and the clock never show the start of the file.
    holding: AtomicBool,
    /// Set when libVLC reported a new track or started playing: the audio switch and the volume are applied again from
    /// the clock thread, because a volume set before the audio output exists is lost.
    audio_dirty: AtomicBool,
    /// The last playback time an event reported, in milliseconds; -1 before the first.
    last_ms: AtomicI64,
    /// The length of the media in milliseconds as an event reported it; 0 while unknown.
    length_ms: AtomicI64,
    /// How many times the time wrapped back to the start.
    loop_gen: AtomicU32,
    /// The frame rate of the video track as `f64` bits; 0 while unknown.
    fps_bits: AtomicU64,
    /// The start of time for `opened_ms`.
    base: Instant,
    /// When the player began opening the current media, in milliseconds since `base`.
    opened_ms: AtomicU64,
    /// Wakes the clock thread; the only thing a callback may do besides setting a flag.
    wake: Sender<()>,
}

impl Shared {
    fn new(wake: Sender<()>) -> Self {
        Self {
            started: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            holding: AtomicBool::new(false),
            audio_dirty: AtomicBool::new(false),
            last_ms: AtomicI64::new(-1),
            length_ms: AtomicI64::new(0),
            loop_gen: AtomicU32::new(0),
            fps_bits: AtomicU64::new(0),
            base: Instant::now(),
            opened_ms: AtomicU64::new(0),
            wake,
        }
    }

    fn wake(&self) {
        // A closed channel means the engine is going away.
        let _ = self.wake.send(());
    }

    /// A new media starts: nothing of the old one is true any more. The loop count only ever grows.
    fn reset(&self) {
        self.started.store(false, Ordering::Release);
        self.failed.store(false, Ordering::Release);
        self.ended.store(false, Ordering::Release);
        self.holding.store(false, Ordering::Release);
        self.last_ms.store(-1, Ordering::Release);
        self.length_ms.store(0, Ordering::Release);
        self.fps_bits.store(0, Ordering::Release);
        self.opened_ms.store(elapsed_ms(self.base), Ordering::Release);
    }

    /// The first picture is shown: log it once and wake the clock thread.
    fn first_frame(&self) {
        if self.holding.load(Ordering::Acquire) {
            return;
        }
        if !self.started.swap(true, Ordering::AcqRel) {
            let opened = self.opened_ms.load(Ordering::Acquire);
            tracing::info!(
                elapsed_ms = elapsed_ms(self.base).saturating_sub(opened),
                "vlc first frame"
            );
            self.wake();
        }
    }

    /// A time event: the first picture, or a wrap back to the start of the file. Events of one player arrive one at a
    /// time on libVLC's input thread, so the previous reading is the one before.
    fn time_changed(&self, now_ms: i64) {
        if now_ms > 0 {
            self.first_frame();
        }
        let previous = self.last_ms.swap(now_ms, Ordering::AcqRel);
        if wrapped(previous, now_ms, self.length_ms.load(Ordering::Acquire)) {
            self.loop_gen.fetch_add(1, Ordering::AcqRel);
            self.wake();
        }
    }
}

fn elapsed_ms(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// The libVLC event types the player listens to.
const EVENTS: [c_int; 8] = [
    sys::libvlc_event_e_libvlc_MediaPlayerPlaying,
    sys::libvlc_event_e_libvlc_MediaPlayerVout,
    sys::libvlc_event_e_libvlc_MediaPlayerTimeChanged,
    sys::libvlc_event_e_libvlc_MediaPlayerLengthChanged,
    sys::libvlc_event_e_libvlc_MediaPlayerESAdded,
    sys::libvlc_event_e_libvlc_MediaPlayerPaused,
    sys::libvlc_event_e_libvlc_MediaPlayerEndReached,
    sys::libvlc_event_e_libvlc_MediaPlayerEncounteredError,
];

/// The libVLC event callback. It runs on a libVLC thread and calls nothing of libVLC.
///
/// # Safety
/// `event` is a valid event for the duration of the call and `data` is the `Shared` pointer passed to
/// `libvlc_event_attach`, which stays alive until every event is detached (libVLC's detach waits for running callbacks).
unsafe extern "C" fn on_event(event: *const sys::libvlc_event_t, data: *mut c_void) {
    if event.is_null() || data.is_null() {
        return;
    }
    // SAFETY: `data` is the `Arc<Shared>` pointer registered by `Player::open` and kept alive by the player until the
    // detach in its `Drop` returned.
    let shared = unsafe { &*data.cast::<Shared>() };
    // SAFETY: libVLC passes a valid event that outlives this call.
    let event = unsafe { &*event };
    match event.type_ {
        sys::libvlc_event_e_libvlc_MediaPlayerVout => {
            // SAFETY: the union member that belongs to this event type is the one libVLC filled.
            if unsafe { event.u.media_player_vout.new_count } > 0 {
                shared.first_frame();
            }
        }
        sys::libvlc_event_e_libvlc_MediaPlayerTimeChanged => {
            // SAFETY: the union member that belongs to this event type is the one libVLC filled.
            shared.time_changed(unsafe { event.u.media_player_time_changed.new_time });
        }
        sys::libvlc_event_e_libvlc_MediaPlayerLengthChanged => {
            // SAFETY: the union member that belongs to this event type is the one libVLC filled.
            shared.length_ms.store(
                unsafe { event.u.media_player_length_changed.new_length },
                Ordering::Release,
            );
        }
        sys::libvlc_event_e_libvlc_MediaPlayerPlaying | sys::libvlc_event_e_libvlc_MediaPlayerESAdded => {
            shared.audio_dirty.store(true, Ordering::Release);
            shared.wake();
        }
        sys::libvlc_event_e_libvlc_MediaPlayerPaused => shared.wake(),
        sys::libvlc_event_e_libvlc_MediaPlayerEndReached => {
            shared.ended.store(true, Ordering::Release);
            shared.wake();
        }
        sys::libvlc_event_e_libvlc_MediaPlayerEncounteredError => {
            shared.failed.store(true, Ordering::Release);
            shared.wake();
        }
        _ => {}
    }
}

/// A libVLC media pointer the state owns.
struct MediaPtr(*mut sys::libvlc_media_t);

// SAFETY: a media is only released through the state's lock, and libVLC's media API may be called from any thread.
unsafe impl Send for MediaPtr {}

/// What a Heavy pause remembers of the file it stopped: the position in milliseconds, when the first frame had been shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Released {
    position_ms: Option<i64>,
}

/// What the commands change; every command holds the lock for its whole libVLC work, so changes apply in order.
struct State {
    media: MediaPtr,
    source: CString,
    looping: bool,
    hardware_decoding: bool,
    stretch: Stretch,
    /// The surface size in pixels, which the stretch arguments follow (DESK-05).
    size: (u32, u32),
    /// Whether this player plays sound: only the master clock does (D-02).
    audio_on: bool,
    /// Whether the page mute is on (the audio controller's mute: a follower, a wallpaper volume of 0). It switches the
    /// audio track off, so nothing stays muted when the renderer ends (D-045).
    page_muted: bool,
    /// Where a Heavy pause stopped the file; `Some` while the decoder and the video output are released (D-044).
    released: Option<Released>,
    /// Whether libVLC's adjust filter was switched on (the first picture control does it).
    adjust_enabled: bool,
    /// The playback speed of the property set (PROP-05), when it has set one: a new input starts at rate 1, so it is
    /// put back after every rebuilt media and every Heavy resume.
    set_speed: Option<f64>,
}

/// A libVLC player embedded in the desktop surface, playing a video.
pub struct Player {
    vlc: Vlc,
    instance: *mut sys::libvlc_instance_t,
    player: *mut sys::libvlc_media_player_t,
    /// The player's event manager and the events attached to it, detached before anything is released.
    manager: *mut sys::libvlc_event_manager_t,
    attached: Vec<c_int>,
    /// The `Arc<Shared>` the callbacks read, as the raw pointer libVLC holds; given back in `Drop`.
    data: *const Shared,
    shared: Arc<Shared>,
    /// The channel the callbacks wake; only the clock thread waits on it.
    events: Mutex<Receiver<()>>,
    state: Mutex<State>,
    /// Whether the wallpaper is paused (Light and Heavy alike).
    paused: AtomicBool,
}

// SAFETY: the raw pointers are libVLC objects that are only freed in `Drop`, and libVLC's player API may be called from
// any thread (the callbacks are the only place it must not be). The pointers are never exposed.
unsafe impl Send for Player {}
// SAFETY: see `Send`; every call goes through libVLC's own locking and the state's lock.
unsafe impl Sync for Player {}

fn start_failure(reason: impl Into<String>) -> EngineError {
    EngineError::Start { reason: reason.into() }
}

impl Player {
    /// Builds the instance, media and player, attaches the events and starts playing in the window `wid`. The sound is
    /// off until [`Player::set_audio`] turns it on. Whatever was built before a failure is released by `Drop`.
    ///
    /// # Errors
    /// When libVLC cannot create the instance, open the file or start playing.
    pub fn open(
        vlc: Vlc,
        wid: Option<u64>,
        source: &str,
        settings: &PlaybackSettings,
        size: (u32, u32),
        extra: &[&str],
    ) -> Result<Self, EngineError> {
        let (wake, events) = mpsc::channel();
        let shared = Arc::new(Shared::new(wake));
        let source =
            CString::new(source).map_err(|_| start_failure("the wallpaper's file name holds a NUL character"))?;
        let mut player = Self {
            vlc,
            instance: ptr::null_mut(),
            player: ptr::null_mut(),
            manager: ptr::null_mut(),
            attached: Vec::new(),
            data: Arc::into_raw(Arc::clone(&shared)),
            shared,
            events: Mutex::new(events),
            state: Mutex::new(State {
                media: MediaPtr(ptr::null_mut()),
                source,
                looping: settings.looping,
                hardware_decoding: settings.hardware_decoding,
                stretch: settings.stretch,
                size,
                audio_on: false,
                page_muted: false,
                released: None,
                adjust_enabled: false,
                set_speed: None,
            }),
            paused: AtomicBool::new(false),
        };
        let options = instance_args(extra);
        let argv: Vec<*const c_char> = options.iter().map(|option| option.as_ptr()).collect();
        let argc = c_int::try_from(argv.len()).map_err(|_| start_failure("too many libVLC options"))?;
        // SAFETY: `argv` holds `argc` pointers to NUL-terminated strings that live in `options` for the call.
        player.instance = unsafe { player.vlc.api.libvlc_new(argc, argv.as_ptr()) };
        if player.instance.is_null() {
            return Err(start_failure(format!(
                "libVLC could not be created: {}",
                player.last_error()
            )));
        }
        // SAFETY: `instance` is live.
        player.player = unsafe { player.vlc.api.libvlc_media_player_new(player.instance) };
        if player.player.is_null() {
            return Err(start_failure(format!(
                "libVLC could not create the player: {}",
                player.last_error()
            )));
        }
        // SAFETY: `player` is live.
        player.manager = unsafe { player.vlc.api.libvlc_media_player_event_manager(player.player) };
        for event in EVENTS {
            // SAFETY: `manager` belongs to the live player; `on_event` has the callback signature; `data` stays valid
            // until `Drop` detaches every event.
            let attached = unsafe {
                player
                    .vlc
                    .api
                    .libvlc_event_attach(player.manager, event, Some(on_event), player.data.cast_mut().cast())
            };
            if attached != 0 {
                return Err(start_failure("libVLC refused an event callback"));
            }
            player.attached.push(event);
        }
        if let Some(wid) = wid {
            // SAFETY: `player` is live; the window handle is the surface's, which outlives the player.
            unsafe {
                player
                    .vlc
                    .api
                    .libvlc_media_player_set_hwnd(player.player, wid as usize as *mut c_void);
            }
        }
        // SAFETY: `player` is live. The wallpaper takes no input: the desktop's own windows do.
        unsafe {
            player.vlc.api.libvlc_video_set_key_input(player.player, 0);
            player.vlc.api.libvlc_video_set_mouse_input(player.player, 0);
        }
        {
            let mut state = player.state.lock().unwrap_or_else(PoisonError::into_inner);
            player.shared.reset();
            player.begin(&mut state, None)?;
        }
        Ok(player)
    }

    /// A player on dummy video and audio outputs, in no window: the crate's own tests play real files without a desktop
    /// or a sound. Only built with the `test-support` feature, so no app has a flag that does this.
    ///
    /// # Errors
    /// As [`Player::open`].
    #[cfg(feature = "test-support")]
    pub fn open_for_tests(
        vlc: Vlc,
        source: &Path,
        settings: &PlaybackSettings,
        size: (u32, u32),
    ) -> Result<Self, EngineError> {
        Self::open(
            vlc,
            None,
            &source.to_string_lossy(),
            settings,
            size,
            &["--vout=dummy", "--aout=dummy"],
        )
    }

    /// The version text of the loaded libVLC.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.vlc.version
    }

    /// Where the loaded libVLC came from.
    #[must_use]
    pub fn library_path(&self) -> &Path {
        &self.vlc.path
    }

    /// libVLC's message for the last failed call of this thread, or a stand-in when it has none.
    fn last_error(&self) -> String {
        // SAFETY: takes no arguments; returns null or a NUL-terminated string owned by libVLC that is copied here.
        let message = unsafe { self.vlc.api.libvlc_errmsg() };
        if message.is_null() {
            return "no reason given".to_owned();
        }
        // SAFETY: not null, and NUL-terminated by libVLC.
        let text = unsafe { CStr::from_ptr(message) }.to_string_lossy().trim().to_owned();
        if text.is_empty() {
            "no reason given".to_owned()
        } else {
            text
        }
    }

    /// A new media of the state's file with the options of its loop and decoder settings.
    fn new_media(&self, state: &State) -> Result<*mut sys::libvlc_media_t, EngineError> {
        // SAFETY: `instance` is live and `source` is a NUL-terminated UTF-8 path.
        let media = unsafe { self.vlc.api.libvlc_media_new_path(self.instance, state.source.as_ptr()) };
        if media.is_null() {
            return Err(start_failure(format!(
                "libVLC could not open the file: {}",
                self.last_error()
            )));
        }
        for option in media_options(state.looping, state.hardware_decoding) {
            let Ok(option) = CString::new(option) else {
                continue;
            };
            // SAFETY: `media` is live and `option` is a NUL-terminated string libVLC copies.
            unsafe { self.vlc.api.libvlc_media_add_option(media, option.as_ptr()) };
        }
        Ok(media)
    }

    /// Plays the state's file from the start, or from `position_ms`, on the same player: the media is built again with the
    /// current options (the loop count is fixed when a media is created), the stretch, the sound and a held pause carry
    /// over. The old media stops first, so no event of it reaches the new one.
    fn begin(&self, state: &mut State, position_ms: Option<i64>) -> Result<(), EngineError> {
        // SAFETY: `player` is live for as long as `self`.
        unsafe { self.vlc.api.libvlc_media_player_stop(self.player) };
        self.shared.reset();
        let media = self.new_media(state)?;
        // SAFETY: `player` and `media` are live; the player takes its own reference to the media.
        unsafe { self.vlc.api.libvlc_media_player_set_media(self.player, media) };
        let old = std::mem::replace(&mut state.media, MediaPtr(media));
        if !old.0.is_null() {
            // SAFETY: the old media is live and released once; the player let go of it in `set_media`.
            unsafe { self.vlc.api.libvlc_media_release(old.0) };
        }
        self.apply_stretch(state);
        let position_ms = position_ms.filter(|ms| *ms > 0);
        self.shared.holding.store(position_ms.is_some(), Ordering::Release);
        // SAFETY: `player` is live and has its media.
        if unsafe { self.vlc.api.libvlc_media_player_play(self.player) } != 0 {
            self.shared.holding.store(false, Ordering::Release);
            return Err(start_failure(format!(
                "libVLC could not start playing: {}",
                self.last_error()
            )));
        }
        self.apply_sound(state);
        self.apply_set_speed(state);
        if let Some(ms) = position_ms {
            self.seek_when_ready(ms);
        }
        if self.paused.load(Ordering::Acquire) {
            // SAFETY: `player` is live.
            unsafe { self.vlc.api.libvlc_media_player_set_pause(self.player, 1) };
        }
        Ok(())
    }

    /// Sets the aspect ratio, the crop and the scale the stretch mode asks for on the surface's size (DESK-05).
    fn apply_stretch(&self, state: &State) {
        let args = stretch_args(state.stretch, state.size);
        let aspect = args.aspect.and_then(|text| CString::new(text).ok());
        let crop = args.crop.and_then(|text| CString::new(text).ok());
        // SAFETY: `player` is live; a null pointer resets the setting, otherwise the strings are NUL-terminated and
        // libVLC copies them.
        unsafe {
            self.vlc
                .api
                .libvlc_video_set_aspect_ratio(self.player, aspect.as_ref().map_or(ptr::null(), |text| text.as_ptr()));
            self.vlc
                .api
                .libvlc_video_set_crop_geometry(self.player, crop.as_ref().map_or(ptr::null(), |text| text.as_ptr()));
            self.vlc.api.libvlc_video_set_scale(self.player, args.scale);
        }
    }

    /// Applies the audio switch the state asks for. A player that is not the master, or is muted, keeps its audio track
    /// off, so it opens no audio stream (D-02, D-045). libVLC's own volume stays at 100: on Windows it is the volume of
    /// the process's audio session (measured in plan 04-74: libVLC volume 30 gave a session level of 0.027), which the
    /// renderer's audio controller sets for the whole process tree; the level is never a session mute (D-045).
    fn apply_sound(&self, state: &State) {
        let audible = state.audio_on && !state.page_muted;
        // SAFETY: `player` is live for as long as `self`.
        unsafe {
            let track = self.vlc.api.libvlc_audio_get_track(self.player);
            if audible {
                if track < 0
                    && let Some(first) = self.first_audio_track()
                {
                    self.vlc.api.libvlc_audio_set_track(self.player, first);
                }
            } else if track >= 0 {
                self.vlc.api.libvlc_audio_set_track(self.player, -1);
            }
            self.vlc.api.libvlc_audio_set_volume(self.player, FULL_VOLUME);
        }
    }

    /// The id of the first real audio track, when the input has announced one.
    fn first_audio_track(&self) -> Option<c_int> {
        // SAFETY: `player` is live; the list is walked until its null end and released once.
        unsafe {
            let list = self.vlc.api.libvlc_audio_get_track_description(self.player);
            let mut found = None;
            let mut node = list;
            while !node.is_null() {
                if (*node).i_id >= 0 {
                    found = Some((*node).i_id);
                    break;
                }
                node = (*node).p_next;
            }
            if !list.is_null() {
                self.vlc.api.libvlc_track_description_list_release(list);
            }
            found
        }
    }

    /// Pauses or resumes. A Heavy pause remembers the position, stops the player (the decoder and the video output go) and
    /// the resume plays again and seeks to it; no process is suspended (PLAY-05, D-22, D-044).
    ///
    /// # Errors
    /// When the resume cannot start playing again; the file stays released and the next resume tries again.
    pub fn set_paused(&self, paused: bool, heavy: bool) -> Result<(), EngineError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if paused {
            if state.released.is_none() {
                // SAFETY: `player` is live.
                unsafe { self.vlc.api.libvlc_media_player_set_pause(self.player, 1) };
            }
            self.paused.store(true, Ordering::Release);
            if heavy && state.released.is_none() {
                let position_ms = self
                    .has_started()
                    // SAFETY: `player` is live.
                    .then(|| unsafe { self.vlc.api.libvlc_media_player_get_time(self.player) })
                    .filter(|ms| *ms >= 0);
                // SAFETY: `player` is live.
                unsafe { self.vlc.api.libvlc_media_player_stop(self.player) };
                self.shared.reset();
                state.released = Some(Released { position_ms });
                tracing::info!(position = seconds(position_ms.unwrap_or(0)), "heavy pause");
            }
            self.shared.wake();
            return Ok(());
        }
        if let Some(released) = state.released.take() {
            self.paused.store(false, Ordering::Release);
            // The loop, the stretch, the volume and the audio role are the state's: they are set again here. The first
            // frame after the resume is the next first-frame event.
            if let Err(error) = self.resume_released(&mut state, released) {
                self.paused.store(true, Ordering::Release);
                state.released = Some(released);
                return Err(error);
            }
            tracing::info!(position = seconds(released.position_ms.unwrap_or(0)), "heavy resume");
        } else {
            // SAFETY: `player` is live.
            unsafe { self.vlc.api.libvlc_media_player_set_pause(self.player, 0) };
            self.paused.store(false, Ordering::Release);
        }
        self.shared.wake();
        Ok(())
    }

    /// Plays the stopped media again and seeks to where the Heavy pause stopped it.
    fn resume_released(&self, state: &mut State, released: Released) -> Result<(), EngineError> {
        self.shared.reset();
        self.apply_stretch(state);
        let position_ms = released.position_ms.filter(|ms| *ms > 0);
        self.shared.holding.store(position_ms.is_some(), Ordering::Release);
        // SAFETY: `player` is live and still has its media.
        if unsafe { self.vlc.api.libvlc_media_player_play(self.player) } != 0 {
            self.shared.holding.store(false, Ordering::Release);
            return Err(start_failure(format!(
                "libVLC could not play again: {}",
                self.last_error()
            )));
        }
        self.apply_sound(state);
        self.apply_set_speed(state);
        if let Some(ms) = position_ms {
            self.seek_when_ready(ms);
        }
        Ok(())
    }

    /// Puts the property set's playback speed on the input that plays now (a new input starts at rate 1).
    fn apply_set_speed(&self, state: &State) {
        if let Some(speed) = state.set_speed {
            // SAFETY: `player` is live for as long as `self`, and it has its media.
            if unsafe { self.vlc.api.libvlc_media_player_set_rate(self.player, speed as f32) } != 0 {
                tracing::warn!("libVLC refused the playback speed of the property set");
            }
        }
    }

    /// Seeks to `position_ms` once the input is playing: a seek asked for before that is lost, so the call waits (a few
    /// hundred milliseconds in practice, three seconds at most) for the length to be known, seeks, waits for the time to
    /// arrive, and only then announces the first picture, so the held frame never gives way to the start of the file.
    fn seek_when_ready(&self, position_ms: i64) {
        const STEP: Duration = Duration::from_millis(20);
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            // SAFETY: `player` is live for as long as `self`.
            let (state, length) = unsafe {
                (
                    self.vlc.api.libvlc_media_player_get_state(self.player),
                    self.vlc.api.libvlc_media_player_get_length(self.player),
                )
            };
            if state == sys::libvlc_state_t_libvlc_Playing && length > 0 {
                break;
            }
            if state == sys::libvlc_state_t_libvlc_Error || state == sys::libvlc_state_t_libvlc_Ended {
                self.shared.holding.store(false, Ordering::Release);
                return;
            }
            thread::sleep(STEP);
        }
        // SAFETY: `player` is live; the input is playing, so the seek is taken.
        unsafe { self.vlc.api.libvlc_media_player_set_time(self.player, position_ms) };
        let arrival = Instant::now() + Duration::from_millis(1500);
        let mut reached = -1;
        while Instant::now() < arrival {
            // SAFETY: `player` is live for as long as `self`.
            reached = unsafe { self.vlc.api.libvlc_media_player_get_time(self.player) };
            if reached >= position_ms - 250 {
                break;
            }
            thread::sleep(STEP);
        }
        tracing::info!(
            target = seconds(position_ms),
            reached = seconds(reached),
            "vlc seek landed"
        );
        self.shared.holding.store(false, Ordering::Release);
        self.shared.first_frame();
    }

    /// Mutes or unmutes the page: the audio track goes off or on again, whatever the role (the audio controller's mute of a
    /// follower and of a wallpaper volume of 0, D-045). No audio session is ever muted.
    ///
    /// # Errors
    /// Never today; the result keeps the shape of the engine trait.
    pub fn set_page_mute(&self, muted: bool) -> Result<(), EngineError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.page_muted = muted;
        if state.released.is_none() {
            self.apply_sound(&state);
        }
        self.shared.audio_dirty.store(true, Ordering::Release);
        Ok(())
    }

    /// The id of the audio track that plays, or -1 when none does.
    #[must_use]
    pub fn audio_track(&self) -> i32 {
        // SAFETY: `player` is live for as long as `self`.
        unsafe { self.vlc.api.libvlc_audio_get_track(self.player) }
    }

    /// Turns the sound on or off: the master clock plays it, a follower never does (D-02).
    ///
    /// # Errors
    /// Never today; the result keeps the shape of the engine trait.
    pub fn set_audio(&self, on: bool) -> Result<(), EngineError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.audio_on = on;
        if state.released.is_none() {
            self.apply_sound(&state);
        }
        // The track list may not exist yet: the next track or playing event applies it again.
        self.shared.audio_dirty.store(true, Ordering::Release);
        Ok(())
    }

    /// Sets the loop (PLAY-01). The repeat count is fixed when a media is created, so a change builds the media again and
    /// plays on from the current position, or from the start after the end (the legacy `SetLoop`).
    ///
    /// # Errors
    /// When libVLC cannot play the rebuilt media.
    pub fn set_loop(&self, looping: bool) -> Result<(), EngineError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.looping == looping {
            return Ok(());
        }
        state.looping = looping;
        if state.released.is_some() {
            // The loop count lives in the media: build the new one now, the resume plays it from the kept position.
            // A stopped player with a new media stays stopped until the resume plays it.
            let media = self.new_media(&state)?;
            // SAFETY: `player` and `media` are live.
            unsafe { self.vlc.api.libvlc_media_player_set_media(self.player, media) };
            let old = std::mem::replace(&mut state.media, MediaPtr(media));
            if !old.0.is_null() {
                // SAFETY: the old media is live and released once.
                unsafe { self.vlc.api.libvlc_media_release(old.0) };
            }
            return Ok(());
        }
        let position_ms = if self.shared.ended.load(Ordering::Acquire) {
            None
        } else {
            // SAFETY: `player` is live.
            Some(unsafe { self.vlc.api.libvlc_media_player_get_time(self.player) })
        };
        self.begin(&mut state, position_ms)
    }

    /// Sets how the picture is fitted to the surface (DESK-05).
    ///
    /// # Errors
    /// Never today; the result keeps the shape of the engine trait.
    pub fn set_stretch(&self, stretch: Stretch) -> Result<(), EngineError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.stretch = stretch;
        self.apply_stretch(&state);
        Ok(())
    }

    /// The surface changed size: the stretch arguments follow it (libVLC's own window follows its parent).
    pub fn set_size(&self, size: (u32, u32)) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.size != size {
            state.size = size;
            self.apply_stretch(&state);
        }
    }

    /// Plays `source` instead of the current file with `settings` (D-26): the player, its window and its sound role stay.
    ///
    /// # Errors
    /// When libVLC cannot open or play the new file.
    pub fn load_source(&self, source: &Path, settings: &PlaybackSettings) -> Result<(), EngineError> {
        let source = CString::new(source.to_string_lossy().as_bytes())
            .map_err(|_| start_failure("the wallpaper's file name holds a NUL character"))?;
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.source = source;
        state.looping = settings.looping;
        state.hardware_decoding = settings.hardware_decoding;
        state.stretch = settings.stretch;
        // A new file replaces the stopped one: there is nothing left to resume.
        state.released = None;
        self.begin(&mut state, None)
    }

    /// The playback position in seconds, or `None` before the first frame.
    #[must_use]
    pub fn position_s(&self) -> Option<f64> {
        if !self.has_started() {
            return None;
        }
        // SAFETY: `player` is live for as long as `self`.
        let ms = unsafe { self.vlc.api.libvlc_media_player_get_time(self.player) };
        (ms >= 0).then(|| seconds(ms))
    }

    /// The length of the file in seconds, or `None` while it is unknown.
    #[must_use]
    pub fn duration_s(&self) -> Option<f64> {
        // SAFETY: `player` is live for as long as `self`.
        let ms = unsafe { self.vlc.api.libvlc_media_player_get_length(self.player) };
        (ms > 0).then(|| seconds(ms))
    }

    /// One frame in seconds and whether the value is final: the video track's frame rate once the input announced it.
    #[must_use]
    pub fn frame_period(&self) -> (f64, bool) {
        let known = self.shared.fps_bits.load(Ordering::Acquire);
        if known != 0 {
            return (frame_period(Some(f64::from_bits(known))), true);
        }
        if !self.has_started() {
            return (frame_period(None), false);
        }
        // The lock is only tried: a command that holds it (a new source) must not stall a follower's reading.
        let Ok(state) = self.state.try_lock() else {
            return (frame_period(None), false);
        };
        match self.video_frame_rate(state.media.0) {
            Some(fps) => {
                self.shared.fps_bits.store(fps.to_bits(), Ordering::Release);
                (frame_period(Some(fps)), true)
            }
            None => (frame_period(None), false),
        }
    }

    /// The frame rate of the first video track of `media`, when it has one.
    fn video_frame_rate(&self, media: *mut sys::libvlc_media_t) -> Option<f64> {
        if media.is_null() {
            return None;
        }
        let mut tracks: *mut *mut sys::libvlc_media_track_t = ptr::null_mut();
        // SAFETY: `media` is live (the state's lock is held); libVLC fills `tracks` with `count` live entries.
        let count = unsafe { self.vlc.api.libvlc_media_tracks_get(media, &raw mut tracks) };
        if tracks.is_null() {
            return None;
        }
        let mut rate = None;
        for index in 0..count as usize {
            // SAFETY: `index` is below the `count` libVLC returned, and every entry is a live track.
            let track = unsafe { &**tracks.add(index) };
            if track.i_type != sys::libvlc_track_type_t_libvlc_track_video {
                continue;
            }
            // SAFETY: for a video track the union member is the video description (or null).
            let video = unsafe { track.__bindgen_anon_1.video };
            if video.is_null() {
                continue;
            }
            // SAFETY: not null, and owned by the track list that is released below.
            let (num, den) = unsafe { ((*video).i_frame_rate_num, (*video).i_frame_rate_den) };
            if num > 0 && den > 0 {
                rate = Some(f64::from(num) / f64::from(den));
                break;
            }
        }
        // SAFETY: `tracks` and `count` are what `libvlc_media_tracks_get` returned, released once.
        unsafe { self.vlc.api.libvlc_media_tracks_release(tracks, count) };
        rate
    }

    /// The playback speed, 1.0 normally.
    #[must_use]
    pub fn speed(&self) -> f64 {
        // SAFETY: `player` is live for as long as `self`.
        f64::from(unsafe { self.vlc.api.libvlc_media_player_get_rate(self.player) })
    }

    /// Sets the playback speed; the follower's drift correction uses it.
    ///
    /// # Errors
    /// When libVLC refuses the speed.
    pub fn set_speed(&self, speed: f64) -> Result<(), EngineError> {
        // SAFETY: `player` is live for as long as `self`.
        let status = unsafe { self.vlc.api.libvlc_media_player_set_rate(self.player, speed as f32) };
        if status == 0 {
            Ok(())
        } else {
            Err(start_failure("libVLC refused the playback speed"))
        }
    }

    /// Sets one option of the adjust filter (the property set's picture controls, PROP-05); the first one switches the
    /// filter on. libVLC keeps the values on the player, so a rebuilt media shows them again.
    ///
    /// # Errors
    /// Never today; the result keeps the shape of the engine trait.
    pub fn set_adjust(&self, adjust: Adjust, value: f32) -> Result<(), EngineError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: `player` is live for as long as `self`; the option is one of libVLC's adjust options.
        unsafe {
            if !state.adjust_enabled {
                self.vlc.api.libvlc_video_set_adjust_int(
                    self.player,
                    sys::libvlc_video_adjust_option_t_libvlc_adjust_Enable as u32,
                    1,
                );
                state.adjust_enabled = true;
            }
            self.vlc
                .api
                .libvlc_video_set_adjust_float(self.player, adjust.option(), value);
        }
        Ok(())
    }

    /// The value libVLC holds for one adjust option now.
    #[must_use]
    pub fn adjust(&self, adjust: Adjust) -> f32 {
        // SAFETY: `player` is live for as long as `self`.
        unsafe { self.vlc.api.libvlc_video_get_adjust_float(self.player, adjust.option()) }
    }

    /// Sets the playback speed of the property set (`speed`, PROP-05) and keeps it for a rebuilt media and a Heavy resume.
    /// The follower's drift correction (`set_speed`) works around it, as it does around mpv's.
    ///
    /// # Errors
    /// When libVLC refuses the speed.
    pub fn set_set_speed(&self, speed: f64) -> Result<(), EngineError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.set_speed = Some(speed);
        if state.released.is_some() {
            // The resume puts it on the input.
            return Ok(());
        }
        self.set_speed(speed)
    }

    /// Jumps to `position_s` seconds.
    ///
    /// # Errors
    /// Never today; the result keeps the shape of the engine trait.
    pub fn seek_exact(&self, position_s: f64) -> Result<(), EngineError> {
        // SAFETY: `player` is live for as long as `self`.
        unsafe {
            self.vlc
                .api
                .libvlc_media_player_set_time(self.player, (position_s * 1000.0) as i64);
        }
        Ok(())
    }

    /// Whether playback is paused.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    /// Whether the first frame of the current media was shown.
    #[must_use]
    pub fn has_started(&self) -> bool {
        self.shared.started.load(Ordering::Acquire)
    }

    /// Whether the media ran to its end (it does not loop).
    #[must_use]
    pub fn has_ended(&self) -> bool {
        self.shared.ended.load(Ordering::Acquire)
    }

    /// Why the file could not be played, once libVLC reported an error before the first frame.
    #[must_use]
    pub fn start_failure(&self) -> Option<String> {
        if self.shared.started.load(Ordering::Acquire) || !self.shared.failed.load(Ordering::Acquire) {
            return None;
        }
        Some(format!("libVLC could not play the file: {}", self.last_error()))
    }

    /// How many times the position wrapped back to the start so far.
    #[must_use]
    pub fn loop_gen(&self) -> u32 {
        self.shared.loop_gen.load(Ordering::Acquire)
    }

    /// Waits up to `timeout` for something the clock cares about. Only the clock thread calls it; it also applies the
    /// sound settings libVLC could not take before its tracks and audio output existed.
    pub fn wait_event(&self, timeout: Duration) -> bool {
        let woken = {
            let guard = self.events.lock().unwrap_or_else(PoisonError::into_inner);
            match guard.recv_timeout(timeout) {
                Ok(()) => {
                    // One wake covers a burst of events.
                    while guard.try_recv().is_ok() {}
                    true
                }
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => {
                    drop(guard);
                    thread::sleep(timeout);
                    false
                }
            }
        };
        if self.shared.audio_dirty.swap(false, Ordering::AcqRel) {
            let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            if state.released.is_none() {
                self.apply_sound(&state);
            }
        }
        woken
    }
}

/// libVLC's own volume, always: the audio session's level carries the wallpaper volume.
const FULL_VOLUME: c_int = 100;

/// Milliseconds as seconds.
fn seconds(ms: i64) -> f64 {
    ms as f64 / 1000.0
}

impl Drop for Player {
    fn drop(&mut self) {
        // Detach first: libVLC waits for a running callback, and no later one can reach the data.
        for event in self.attached.drain(..) {
            // SAFETY: the event was attached to this manager with these same arguments.
            unsafe {
                self.vlc
                    .api
                    .libvlc_event_detach(self.manager, event, Some(on_event), self.data.cast_mut().cast());
            }
        }
        if !self.player.is_null() {
            // SAFETY: `player` is live and released once, below.
            unsafe { self.vlc.api.libvlc_media_player_stop(self.player) };
            // SAFETY: as above; nothing uses the player afterwards.
            unsafe { self.vlc.api.libvlc_media_player_release(self.player) };
            self.player = ptr::null_mut();
        }
        let media = std::mem::replace(
            &mut self.state.get_mut().unwrap_or_else(PoisonError::into_inner).media,
            MediaPtr(ptr::null_mut()),
        );
        if !media.0.is_null() {
            // SAFETY: `media` is live and released once.
            unsafe { self.vlc.api.libvlc_media_release(media.0) };
        }
        if !self.instance.is_null() {
            // SAFETY: `instance` is live and released once, after the player and media that belong to it.
            unsafe { self.vlc.api.libvlc_release(self.instance) };
            self.instance = ptr::null_mut();
        }
        // SAFETY: `data` came from `Arc::into_raw` in `open` and is given back exactly once, after the last detach.
        drop(unsafe { Arc::from_raw(self.data) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared() -> (Shared, Receiver<()>) {
        let (wake, events) = mpsc::channel();
        (Shared::new(wake), events)
    }

    #[test]
    fn the_callbacks_wake_the_clock_once_for_the_first_frame() {
        let (shared, events) = shared();

        shared.first_frame();
        shared.first_frame();

        assert!(shared.started.load(Ordering::Acquire));
        assert!(events.try_recv().is_ok());
        assert!(events.try_recv().is_err(), "the second call wakes nothing");
    }

    #[test]
    fn a_time_that_jumps_back_by_more_than_half_the_length_counts_one_loop() {
        let (shared, events) = shared();
        shared.length_ms.store(5000, Ordering::Release);

        shared.time_changed(1000);
        shared.time_changed(4900);
        assert_eq!(shared.loop_gen.load(Ordering::Acquire), 0);
        while events.try_recv().is_ok() {}
        shared.time_changed(100);

        assert_eq!(shared.loop_gen.load(Ordering::Acquire), 1);
        assert!(events.try_recv().is_ok(), "a wrap wakes the clock");
        shared.time_changed(600);
        assert_eq!(shared.loop_gen.load(Ordering::Acquire), 1);
    }

    #[test]
    fn a_new_media_forgets_the_old_one_but_keeps_the_loop_count() {
        let (shared, _events) = shared();
        shared.length_ms.store(5000, Ordering::Release);
        shared.time_changed(4900);
        shared.time_changed(100);
        shared.ended.store(true, Ordering::Release);

        shared.reset();

        assert!(!shared.started.load(Ordering::Acquire));
        assert!(!shared.ended.load(Ordering::Acquire));
        assert_eq!(shared.last_ms.load(Ordering::Acquire), -1);
        assert_eq!(shared.length_ms.load(Ordering::Acquire), 0);
        assert_eq!(shared.loop_gen.load(Ordering::Acquire), 1);
    }
}
