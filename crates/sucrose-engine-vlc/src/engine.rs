//! The libVLC player behind the [`Engine`] trait: loads the bundled libVLC (only the renderer does, D-028), builds the
//! player embedded in the surface window and plays the file, with the clock reads the follower needs.
//!
//! libVLC calls its event callbacks on its own threads and deadlocks when a callback calls back into the player, so
//! the callback only sets flags and wakes the clock thread through a channel; every libVLC call is made from the
//! renderer's own threads.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    path::Path,
    ptr,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use sucrose_core::settings::Stretch;
use sucrose_engine::{
    PauseLevel,
    engine::{Engine, EngineClock, EngineError, Started},
    sync::frame_period,
};
use sucrose_ipc::protocol::{Assignment, PlaybackSettings};

use crate::{
    loader::{self, LoadError, Vlc},
    sys,
};

/// The engine's name in the log.
const NAME: &str = "Vlc";

/// How many times the media repeats when the wallpaper loops (the legacy `BuildMedia`): libVLC restarts the input
/// itself, which avoids the blank window a restart after `EndReached` leaves.
const REPEAT: u32 = 65_535;

/// The options of the libVLC instance. The first five keep the user's own VLC configuration, Lua scripts, network
/// metadata lookups and the title overlay out of a wallpaper (T-04-157); the rest are the legacy VlcPlayer's (engines.md
/// section 9), with the screen saver left to the Windows rule.
const INSTANCE_OPTIONS: [&str; 13] = [
    "--ignore-config",
    "--no-lua",
    "--no-metadata-network-access",
    "--no-sub-autodetect-file",
    "--no-video-title-show",
    "--no-osd",
    "--no-spu",
    "--no-stats",
    "--no-drop-late-frames",
    "--no-snapshot-preview",
    "--video-filter=adjust",
    "--no-disable-screensaver",
    "--quiet",
];

/// Everything a libVLC event callback and the clock thread share.
struct Shared {
    /// Set once the first picture is on the surface.
    started: AtomicBool,
    /// Set when libVLC reports an error; read as a start failure while the first picture has not come.
    failed: AtomicBool,
    /// Set when the media ran to its end without looping.
    ended: AtomicBool,
    /// When the engine began opening the file, for the first-frame time in the log.
    opened: Instant,
    /// Wakes the clock thread; the only thing a callback may do besides setting a flag.
    wake: Sender<()>,
}

impl Shared {
    fn wake(&self) {
        // A closed channel means the engine is going away.
        let _ = self.wake.send(());
    }

    /// The first picture is shown: log it once and wake the clock thread.
    fn first_frame(&self) {
        if !self.started.swap(true, Ordering::AcqRel) {
            tracing::info!(elapsed_ms = elapsed_ms(self.opened), "vlc first frame");
            self.wake();
        }
    }
}

fn elapsed_ms(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// The libVLC event types the engine listens to.
const EVENTS: [c_int; 5] = [
    sys::libvlc_event_e_libvlc_MediaPlayerPlaying,
    sys::libvlc_event_e_libvlc_MediaPlayerVout,
    sys::libvlc_event_e_libvlc_MediaPlayerTimeChanged,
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
    // SAFETY: `data` is the `Arc<Shared>` pointer registered by `VlcEngine::open` and kept alive by the engine until
    // the detach in its `Drop` returned.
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
            if unsafe { event.u.media_player_time_changed.new_time } > 0 {
                shared.first_frame();
            }
        }
        sys::libvlc_event_e_libvlc_MediaPlayerPlaying => shared.wake(),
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

/// A libVLC player embedded in the desktop surface, playing a video.
pub struct VlcEngine {
    vlc: Vlc,
    instance: *mut sys::libvlc_instance_t,
    media: *mut sys::libvlc_media_t,
    player: *mut sys::libvlc_media_player_t,
    /// The player's event manager and the events attached to it, detached before anything is released.
    manager: *mut sys::libvlc_event_manager_t,
    attached: Vec<c_int>,
    /// The `Arc<Shared>` the callbacks read, as the raw pointer libVLC holds; given back in `Drop`.
    data: *const Shared,
    shared: Arc<Shared>,
    /// The channel the callbacks wake; only the clock thread waits on it.
    events: Mutex<Receiver<()>>,
    /// Whether the wallpaper is paused (Light and Heavy alike).
    paused: AtomicBool,
}

// SAFETY: the raw pointers are libVLC objects that are only freed in `Drop`, and libVLC's player API may be called from
// any thread (the callbacks are the only place it must not be). The pointers are never exposed.
unsafe impl Send for VlcEngine {}
// SAFETY: see `Send`; every call goes through libVLC's own locking.
unsafe impl Sync for VlcEngine {}

/// Loads the bundled libVLC (only the renderer does) and starts the player embedded in the window `wid`. libVLC follows
/// its parent window by itself, so no [`SurfacePump`](sucrose_engine::SurfacePump) is returned.
pub fn start(wid: u64, assignment: &Assignment) -> Result<Started, EngineError> {
    let opened = Instant::now();
    let vlc = loader::load_default().map_err(load_failure)?;
    let engine = VlcEngine::open(vlc, wid, assignment, opened)?;
    tracing::info!(
        version = %engine.vlc.version,
        path = %engine.vlc.path.display(),
        volume = assignment.settings.volume,
        looping = assignment.settings.looping,
        "vlc player started"
    );
    Ok(Started {
        engine: Arc::new(engine),
        pump: None,
    })
}

/// The failure of loading libVLC, as the reason and repair hint the service shows (D-20).
fn load_failure(error: LoadError) -> EngineError {
    tracing::error!(%error, hint = error.hint(), "libVLC cannot be loaded");
    let reason = match &error {
        LoadError::NotFound { .. } => "libVLC was not found.".to_owned(),
        LoadError::UnsupportedVersion { found } if found.is_empty() => "libVLC reports no version.".to_owned(),
        other => other.to_string(),
    };
    EngineError::Missing {
        reason,
        hint: error.hint().to_owned(),
    }
}

/// The options of the libVLC instance, as C strings.
fn instance_options() -> Vec<CString> {
    INSTANCE_OPTIONS
        .iter()
        .filter_map(|option| CString::new(*option).ok())
        .collect()
}

/// The options of one media (the legacy `BuildMedia`): the repeat count when it loops, and whether it may decode on
/// the GPU.
fn media_options(settings: &PlaybackSettings) -> Vec<String> {
    let mut options = Vec::new();
    if settings.looping {
        options.push(format!(":input-repeat={REPEAT}"));
    }
    options.push(if settings.hardware_decoding {
        ":avcodec-hw=any".to_owned()
    } else {
        ":avcodec-hw=none".to_owned()
    });
    options
}

fn start_failure(reason: impl Into<String>) -> EngineError {
    EngineError::Start { reason: reason.into() }
}

impl VlcEngine {
    /// Builds the instance, media and player, attaches the events and starts playing. Whatever was built before a
    /// failure is released by `Drop`.
    fn open(vlc: Vlc, wid: u64, assignment: &Assignment, opened: Instant) -> Result<Self, EngineError> {
        let (wake, events) = mpsc::channel();
        let shared = Arc::new(Shared {
            started: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            opened,
            wake,
        });
        let mut engine = Self {
            vlc,
            instance: ptr::null_mut(),
            media: ptr::null_mut(),
            player: ptr::null_mut(),
            manager: ptr::null_mut(),
            attached: Vec::new(),
            data: Arc::into_raw(Arc::clone(&shared)),
            shared,
            events: Mutex::new(events),
            paused: AtomicBool::new(false),
        };

        let options = instance_options();
        let argv: Vec<*const c_char> = options.iter().map(|option| option.as_ptr()).collect();
        let argc = c_int::try_from(argv.len()).map_err(|_| start_failure("too many libVLC options"))?;
        // SAFETY: `argv` holds `argc` pointers to NUL-terminated strings that live in `options` for the call.
        engine.instance = unsafe { engine.vlc.api.libvlc_new(argc, argv.as_ptr()) };
        if engine.instance.is_null() {
            return Err(start_failure(format!(
                "libVLC could not be created: {}",
                engine.last_error()
            )));
        }

        let source = CString::new(assignment.source.as_str())
            .map_err(|_| start_failure("the wallpaper's file name holds a NUL character"))?;
        // SAFETY: `instance` is the live instance above and `source` is a NUL-terminated UTF-8 path.
        engine.media = unsafe { engine.vlc.api.libvlc_media_new_path(engine.instance, source.as_ptr()) };
        if engine.media.is_null() {
            return Err(start_failure(format!(
                "libVLC could not open the file: {}",
                engine.last_error()
            )));
        }
        for option in media_options(&assignment.settings) {
            let option = CString::new(option).map_err(|_| start_failure("a media option holds a NUL character"))?;
            // SAFETY: `media` is live and `option` is a NUL-terminated string libVLC copies.
            unsafe { engine.vlc.api.libvlc_media_add_option(engine.media, option.as_ptr()) };
        }

        // SAFETY: `instance` is live.
        engine.player = unsafe { engine.vlc.api.libvlc_media_player_new(engine.instance) };
        if engine.player.is_null() {
            return Err(start_failure(format!(
                "libVLC could not create the player: {}",
                engine.last_error()
            )));
        }
        // SAFETY: `player` and `media` are live; the player takes its own reference to the media.
        unsafe {
            engine
                .vlc
                .api
                .libvlc_media_player_set_media(engine.player, engine.media)
        };

        // SAFETY: `player` is live.
        engine.manager = unsafe { engine.vlc.api.libvlc_media_player_event_manager(engine.player) };
        for event in EVENTS {
            // SAFETY: `manager` belongs to the live player; `on_event` has the callback signature; `data` stays
            // valid until `Drop` detaches every event.
            let attached = unsafe {
                engine
                    .vlc
                    .api
                    .libvlc_event_attach(engine.manager, event, Some(on_event), engine.data.cast_mut().cast())
            };
            if attached != 0 {
                return Err(start_failure("libVLC refused an event callback"));
            }
            engine.attached.push(event);
        }

        // SAFETY: `player` is live; the window handle is the surface's, which outlives the engine.
        unsafe {
            engine
                .vlc
                .api
                .libvlc_media_player_set_hwnd(engine.player, wid as usize as *mut c_void);
            // The wallpaper takes no input: the desktop's own windows do.
            engine.vlc.api.libvlc_video_set_key_input(engine.player, 0);
            engine.vlc.api.libvlc_video_set_mouse_input(engine.player, 0);
        }
        // SAFETY: `player` is live.
        let volume = unsafe {
            engine
                .vlc
                .api
                .libvlc_audio_set_volume(engine.player, c_int::from(assignment.settings.volume))
        };
        if volume != 0 {
            tracing::warn!(
                volume = assignment.settings.volume,
                "libVLC refused the starting volume"
            );
        }
        // SAFETY: `player` is live and has its media and window.
        if unsafe { engine.vlc.api.libvlc_media_player_play(engine.player) } != 0 {
            return Err(start_failure(format!(
                "libVLC could not start playing: {}",
                engine.last_error()
            )));
        }
        Ok(engine)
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
}

impl Drop for VlcEngine {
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
        if !self.media.is_null() {
            // SAFETY: `media` is live and released once.
            unsafe { self.vlc.api.libvlc_media_release(self.media) };
            self.media = ptr::null_mut();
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

impl Engine for VlcEngine {
    fn name(&self) -> &'static str {
        NAME
    }

    /// A Heavy pause is treated like a Light one until the engine releases its decoder (the trait allows it).
    fn set_paused(&self, paused: bool, _level: PauseLevel) -> Result<(), EngineError> {
        // SAFETY: `player` is live for as long as `self`.
        unsafe {
            self.vlc
                .api
                .libvlc_media_player_set_pause(self.player, c_int::from(paused))
        };
        self.paused.store(paused, Ordering::Release);
        Ok(())
    }

    fn set_volume(&self, volume: u8) -> Result<(), EngineError> {
        // SAFETY: `player` is live for as long as `self`.
        let status = unsafe {
            self.vlc
                .api
                .libvlc_audio_set_volume(self.player, c_int::from(volume.min(100)))
        };
        if status == 0 {
            Ok(())
        } else {
            Err(start_failure("libVLC refused the volume"))
        }
    }

    fn set_loop(&self, _looping: bool) -> Result<(), EngineError> {
        Err(EngineError::Unsupported {
            what: "Changing the loop of libVLC".to_owned(),
        })
    }

    fn set_stretch(&self, _stretch: Stretch) -> Result<(), EngineError> {
        Err(EngineError::Unsupported {
            what: "Changing the stretch of libVLC".to_owned(),
        })
    }

    fn load_source(&self, _source: &Path, _settings: &PlaybackSettings) -> Result<(), EngineError> {
        Err(EngineError::Unsupported {
            what: "Loading another file into libVLC".to_owned(),
        })
    }

    fn clock(&self) -> Option<&dyn EngineClock> {
        Some(self)
    }
}

impl EngineClock for VlcEngine {
    fn position_s(&self) -> Option<f64> {
        if !self.has_started() {
            return None;
        }
        // SAFETY: `player` is live for as long as `self`.
        let ms = unsafe { self.vlc.api.libvlc_media_player_get_time(self.player) };
        (ms >= 0).then(|| ms as f64 / 1000.0)
    }

    fn duration_s(&self) -> Option<f64> {
        // SAFETY: `player` is live for as long as `self`.
        let ms = unsafe { self.vlc.api.libvlc_media_player_get_length(self.player) };
        (ms > 0).then(|| ms as f64 / 1000.0)
    }

    /// libVLC is not asked for the frame rate yet: the default band is used and never final.
    fn frame_period(&self) -> (f64, bool) {
        (frame_period(None), false)
    }

    fn speed(&self) -> f64 {
        // SAFETY: `player` is live for as long as `self`.
        f64::from(unsafe { self.vlc.api.libvlc_media_player_get_rate(self.player) })
    }

    fn set_speed(&self, speed: f64) -> Result<(), EngineError> {
        // SAFETY: `player` is live for as long as `self`.
        let status = unsafe { self.vlc.api.libvlc_media_player_set_rate(self.player, speed as f32) };
        if status == 0 {
            Ok(())
        } else {
            Err(start_failure("libVLC refused the playback speed"))
        }
    }

    fn seek_exact(&self, position_s: f64) -> Result<(), EngineError> {
        // SAFETY: `player` is live for as long as `self`.
        unsafe {
            self.vlc
                .api
                .libvlc_media_player_set_time(self.player, (position_s * 1000.0) as i64);
        }
        Ok(())
    }

    fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    fn has_started(&self) -> bool {
        self.shared.started.load(Ordering::Acquire)
    }

    fn start_failure(&self) -> Option<String> {
        if self.shared.started.load(Ordering::Acquire) || !self.shared.failed.load(Ordering::Acquire) {
            return None;
        }
        Some(format!("libVLC could not play the file: {}", self.last_error()))
    }

    fn loop_gen(&self) -> u32 {
        0
    }

    fn wait_event(&self, timeout: Duration) -> bool {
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(options: &[CString]) -> Vec<String> {
        options
            .iter()
            .map(|option| option.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn the_instance_never_reads_the_users_vlc_configuration_or_runs_scripts() {
        let options = text(&instance_options());

        assert_eq!(options.len(), INSTANCE_OPTIONS.len());
        for required in [
            "--ignore-config",
            "--no-lua",
            "--no-metadata-network-access",
            "--no-sub-autodetect-file",
        ] {
            assert!(options.iter().any(|option| option == required), "{required}");
        }
        assert!(options.iter().all(|option| option.starts_with("--")), "{options:?}");
    }

    #[test]
    fn the_instance_carries_the_legacy_vlc_options() {
        let options = text(&instance_options());

        for legacy in [
            "--no-osd",
            "--no-spu",
            "--no-stats",
            "--no-drop-late-frames",
            "--no-snapshot-preview",
            "--video-filter=adjust",
            "--no-disable-screensaver",
        ] {
            assert!(options.iter().any(|option| option == legacy), "{legacy}");
        }
    }

    #[test]
    fn a_looping_wallpaper_repeats_the_input_and_the_gpu_setting_picks_the_decoder() {
        let looping = PlaybackSettings {
            looping: true,
            hardware_decoding: true,
            ..PlaybackSettings::default()
        };
        let once = PlaybackSettings {
            looping: false,
            hardware_decoding: false,
            ..PlaybackSettings::default()
        };

        assert_eq!(media_options(&looping), [":input-repeat=65535", ":avcodec-hw=any"]);
        assert_eq!(media_options(&once), [":avcodec-hw=none"]);
    }

    #[test]
    fn a_missing_libvlc_is_reported_as_missing_with_its_repair_hint() {
        let error = load_failure(LoadError::NotFound { searched: Vec::new() });

        let EngineError::Missing { reason, hint } = error else {
            panic!("a missing library is not Missing: {error:?}");
        };
        assert_eq!(reason, "libVLC was not found.");
        assert!(hint.contains("fetch-engines"), "{hint}");
    }

    #[test]
    fn a_libvlc_of_another_major_version_is_reported_as_missing_not_played() {
        let error = load_failure(LoadError::UnsupportedVersion {
            found: "4.0.0-dev".to_owned(),
        });

        let EngineError::Missing { reason, hint } = error else {
            panic!("an unsupported version is not Missing: {error:?}");
        };
        assert!(reason.contains("4.0.0-dev"), "{reason}");
        assert!(hint.contains("3.x"), "{hint}");
    }

    #[test]
    fn the_callbacks_wake_the_clock_once_for_the_first_frame() {
        let (wake, events) = mpsc::channel();
        let shared = Shared {
            started: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            opened: Instant::now(),
            wake,
        };

        shared.first_frame();
        shared.first_frame();

        assert!(shared.started.load(Ordering::Acquire));
        assert!(events.try_recv().is_ok());
        assert!(events.try_recv().is_err(), "the second call wakes nothing");
    }
}
