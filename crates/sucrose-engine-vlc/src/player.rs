//! The libVLC player: the instance, the media and the player embedded in the surface window, the event channel and the
//! state the clock reads. It is what [`VlcEngine`](crate::engine::VlcEngine) drives through the engine traits.
//!
//! libVLC calls its event callbacks on its own threads and deadlocks when a callback calls back into the player
//! (T-04-159), so a callback only sets flags and wakes the clock thread through a channel; every libVLC call is made from
//! the renderer's own threads.
//!
//! The commands (pause, loop, stretch, a new source) go through one lock ([`Commands`]), and two threads never wait for
//! it: the thread that owns the surface (the process main thread on macOS) and the clock thread, which that thread joins
//! at the end. A new source, a rebuilt media and the stop of a Heavy pause hold the lock while libVLC ends the old input
//! (`release_input_thread` in lib/media_player.c, under libVLC's own input lock, which nearly every call takes for a
//! moment). libVLC then joins the input thread, that one its decoders, a decoder that is opening a video output waits for
//! the output's thread, and on macOS that one waits for the main thread (`dispatch_sync` in caopengllayer.m,
//! `waitUntilDone:YES` in macosx.m). A main thread that waited for the lock would close that circle.
//!
//! On macOS libVLC draws into the surface's view and its video output talks to the main thread while it opens and
//! closes. A player that is dropped on the main thread therefore stops on a helper thread while the main run loop turns,
//! for at most [`STOP_LIMIT`]. A Mac whose OpenGL is not accelerated gets no video output at all, so there the first
//! frame is announced only with a video output, and an input that stays without one for [`FIRST_FRAME_LIMIT`] is a
//! failed start.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    fs::File,
    io::Read as _,
    ops::{Deref, DerefMut},
    path::Path,
    ptr,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, TryLockError,
        atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

#[cfg(target_os = "macos")]
use std::sync::atomic::AtomicUsize;

#[cfg(target_os = "macos")]
use objc2::{MainThreadMarker, rc::Retained, runtime::AnyObject};
use sucrose_core::settings::Stretch;
use sucrose_engine::{engine::EngineError, sync::frame_period};
use sucrose_ipc::protocol::PlaybackSettings;

use crate::{
    loader::Vlc,
    options::{REPEAT, instance_args, is_gif, media_options, start_option, stretch_args, wrapped},
    properties::{Adjust, SPEED_MAX},
    sys,
    vlccore::ChildrenWrite,
};

/// Everything a libVLC event callback and the clock thread share.
struct Shared {
    /// Set once the first picture of the current media is on the surface.
    started: AtomicBool,
    /// Set when libVLC reports an error; read as a start failure while the first picture has not come.
    failed: AtomicBool,
    /// Set when the media ran to its end without looping.
    ended: AtomicBool,
    /// While a new input is on its way to a position (a `:start-time` start, or a seek after a Heavy resume), that
    /// position in milliseconds; -1 otherwise. The first picture is announced only once libVLC reports a time past it, a
    /// wrap or the end: libVLC echoes a seek's time at once, through `get_time` and a time event, before any picture of
    /// it is shown, and the new input may show the start of the file first. So the held frame and the clock never take
    /// the start of the file, a black window or the echo for the picture.
    hold_ms: AtomicI64,
    /// Set when libVLC reported a new track or started playing: the audio switch and the volume are applied again from
    /// the clock thread, because a volume set before the audio output exists is lost.
    audio_dirty: AtomicBool,
    /// Set while the current input took over from one that played (a rebuilt media): its audio track is not switched
    /// until it has its video output. libVLC answers a track switch by destroying the video output the old input left
    /// for the new one (es_out's "clean up vout after user action"), and a new output's window is black until its first
    /// picture (debug libvlc-loop-and-resume-black). A first start and a Heavy resume have no such output to lose.
    audio_waits: AtomicBool,
    /// Set while the audio unit of libVLC's output is gone or about to go (macOS): the track was switched, the input ended or
    /// another one takes over. auhal.c frees the unit in `Stop` and keeps its address, and `VolumeSet` uses that address,
    /// so no volume is set until a new unit reports itself. An output that never had a unit has none to misuse.
    audio_unit_gone: AtomicBool,
    /// Set once the current input has its video output (libVLC's vout event).
    video_out: AtomicBool,
    /// When the current input got its video output, in milliseconds since `base`; [`NOT_YET`] before.
    video_out_ms: AtomicU64,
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
    /// Whether a picture needs libVLC's video output to count (macOS): without accelerated OpenGL the input plays, its
    /// time runs and nothing is drawn.
    needs_video_out: bool,
    /// Since when the current input has been playing towards its video output, in milliseconds since `base`: from its
    /// opening, and again from a resume.
    waiting_since_ms: AtomicU64,
    /// Wakes the clock thread; the only thing a callback may do besides setting a flag.
    wake: Sender<()>,
}

impl Shared {
    fn new(wake: Sender<()>) -> Self {
        Self {
            started: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            hold_ms: AtomicI64::new(-1),
            audio_dirty: AtomicBool::new(false),
            audio_waits: AtomicBool::new(false),
            audio_unit_gone: AtomicBool::new(false),
            video_out: AtomicBool::new(false),
            video_out_ms: AtomicU64::new(NOT_YET),
            last_ms: AtomicI64::new(-1),
            length_ms: AtomicI64::new(0),
            loop_gen: AtomicU32::new(0),
            fps_bits: AtomicU64::new(0),
            base: Instant::now(),
            opened_ms: AtomicU64::new(0),
            needs_video_out: false,
            waiting_since_ms: AtomicU64::new(0),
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
        self.hold_ms.store(-1, Ordering::Release);
        self.audio_waits.store(false, Ordering::Release);
        self.video_out.store(false, Ordering::Release);
        self.video_out_ms.store(NOT_YET, Ordering::Release);
        self.last_ms.store(-1, Ordering::Release);
        self.length_ms.store(0, Ordering::Release);
        self.fps_bits.store(0, Ordering::Release);
        self.opened_ms.store(elapsed_ms(self.base), Ordering::Release);
        self.waits_from(elapsed_ms(self.base));
    }

    /// The input plays from `at_ms` since `base` on: the wait for its video output is counted from there.
    fn waits_from(&self, at_ms: u64) {
        self.waiting_since_ms.store(at_ms, Ordering::Release);
    }

    /// Whether the input has played longer than [`FIRST_FRAME_LIMIT`] by `at_ms` without the video output it needs.
    fn lacks_video_output(&self, at_ms: u64) -> bool {
        let waited = at_ms.saturating_sub(self.waiting_since_ms.load(Ordering::Acquire));
        self.needs_video_out
            && !self.video_out.load(Ordering::Acquire)
            && !self.started.load(Ordering::Acquire)
            && u128::from(waited) > FIRST_FRAME_LIMIT.as_millis()
    }

    /// The input has its video output (libVLC's vout event): a pending audio switch can be applied now.
    fn video_out(&self) {
        self.video_out_at(elapsed_ms(self.base));
    }

    /// [`Shared::video_out`] at `at_ms` since `base`; only the first output of an input counts.
    fn video_out_at(&self, at_ms: u64) {
        let _ = self
            .video_out_ms
            .compare_exchange(NOT_YET, at_ms, Ordering::AcqRel, Ordering::Acquire);
        self.video_out.store(true, Ordering::Release);
        self.wake();
    }

    /// Whether the audio track may be switched: the input does not wait for its video output, or it has it, or it will
    /// not get one (it showed a picture, ended or failed).
    fn audio_ready(&self) -> bool {
        !self.audio_waits.load(Ordering::Acquire)
            || self.video_out.load(Ordering::Acquire)
            || self.started.load(Ordering::Acquire)
            || self.ended.load(Ordering::Acquire)
            || self.failed.load(Ordering::Acquire)
    }

    /// The audio unit of libVLC's output goes: no volume until [`Shared::audio_unit_reported`].
    fn audio_unit_goes(&self) {
        self.audio_unit_gone.store(true, Ordering::Release);
    }

    /// libVLC's output reported its volume, which on macOS a new audio unit does once it runs (`StartAnalog` in auhal.c),
    /// and every volume that is set: the volume can be set now, and the clock thread looks whether it has to be.
    fn audio_unit_reported(&self) {
        self.audio_unit_gone.store(false, Ordering::Release);
        self.audio_dirty.store(true, Ordering::Release);
        self.wake();
    }

    /// libVLC reported an error: the input ends.
    fn error(&self) {
        self.failed.store(true, Ordering::Release);
        self.audio_unit_goes();
        self.wake();
    }

    /// The new input is on its way to `position_ms`: its first picture is announced once a time past it is reported.
    fn hold(&self, position_ms: i64) {
        self.hold_ms.store(position_ms, Ordering::Release);
    }

    /// The position the new input is on its way to, while its first picture is held back.
    fn hold_target(&self) -> Option<i64> {
        let target = self.hold_ms.load(Ordering::Acquire);
        (target >= 0).then_some(target)
    }

    /// The input did not start after all: nothing is held back any more, and nothing is announced.
    fn unhold(&self) {
        self.hold_ms.store(-1, Ordering::Release);
    }

    /// The input plays at the held position (or ended there): announce its picture.
    fn end_hold(&self) {
        self.hold_ms.store(-1, Ordering::Release);
        self.first_frame();
    }

    /// The first picture is shown: log it once and wake the clock thread.
    fn first_frame(&self) {
        if self.hold_ms.load(Ordering::Acquire) >= 0 {
            return;
        }
        if self.needs_video_out && !self.video_out.load(Ordering::Acquire) {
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
    /// time on libVLC's input thread, so the previous reading is the one before. While a position is held, only a time
    /// past it (or a wrap, from a position near the end of a looping file, or any time once the input can have played
    /// to the end) says the input plays there: libVLC sends a seek's own time back at once, measured 150 to 260 ms
    /// before the picture at that time is shown, and libVLC's time events come about every 250 ms, so the picture is
    /// announced shortly after it is on screen.
    fn time_changed(&self, now_ms: i64) {
        self.time_changed_at(now_ms, elapsed_ms(self.base));
    }

    /// [`Shared::time_changed`] at `at_ms` since `base`.
    ///
    /// After a Heavy resume libVLC can report the new input's own start (about 15 ms) once, right after its new video
    /// output came and after the seek's echo, and then the time past the position (measured in the real renderer, debug
    /// libvlc-loop-and-resume-black). From a held position past half the file that reading looks like a wrap, and it
    /// released the held frame before libVLC played at the position. So while a position is held, a jump back counts as
    /// the wrap only once the input can have played from the position to the end since its video output came, at the
    /// fastest speed a property set may ask for; an earlier one is not a wrap and is not kept as the previous reading.
    ///
    /// From then on any time ends the hold, because the last 0.3 to 0.4 s of a pass of a GIF are never reported: one of
    /// 600 ms reports about 310 ms in every pass (measured, libVLC 3.0.24), which is neither past a position held there
    /// nor a jump back by more than half the length, and the held frame stayed on the surface.
    fn time_changed_at(&self, now_ms: i64, at_ms: u64) {
        let held = self.hold_ms.load(Ordering::Acquire);
        let length_ms = self.length_ms.load(Ordering::Acquire);
        let previous = self.last_ms.load(Ordering::Acquire);
        let wrap = wrapped(previous, now_ms, length_ms);
        if held >= 0 && wrap && !self.can_have_played_to_the_end(held, length_ms, at_ms) {
            tracing::info!(
                target = seconds(held),
                at = seconds(now_ms),
                "vlc reported the start of the input before the held position, not a wrap"
            );
            return;
        }
        self.last_ms.store(now_ms, Ordering::Release);
        if wrap {
            self.loop_gen.fetch_add(1, Ordering::AcqRel);
            self.wake();
        }
        if held >= 0 {
            if now_ms > held || wrap || (length_ms > 0 && self.can_have_played_to_the_end(held, length_ms, at_ms)) {
                tracing::info!(
                    target = seconds(held),
                    at = seconds(now_ms),
                    wrap,
                    "vlc plays past the held position"
                );
                self.end_hold();
            }
        } else if now_ms > 0 {
            self.first_frame();
        }
    }

    /// Whether the input can have played from `held_ms` to the end of a file of `length_ms` by `at_ms`: it plays from
    /// its video output on (libVLC buffers until then), at most at [`SPEED_MAX`].
    fn can_have_played_to_the_end(&self, held_ms: i64, length_ms: i64, at_ms: u64) -> bool {
        let since = self.video_out_ms.load(Ordering::Acquire);
        if since == NOT_YET {
            return false;
        }
        let played_ms = at_ms.saturating_sub(since) as f64 * SPEED_MAX;
        played_ms >= length_ms.saturating_sub(held_ms).max(0) as f64
    }

    /// The media ran to its end: a held position is reached as far as it can be (the last picture is shown).
    fn end_reached(&self) {
        self.ended.store(true, Ordering::Release);
        self.audio_unit_goes();
        let held = self.hold_ms.load(Ordering::Acquire);
        if held >= 0 {
            tracing::info!(target = seconds(held), "vlc ended at the held position");
            self.end_hold();
        }
        self.wake();
    }
}

/// [`Shared::video_out_ms`] before the input has its video output.
const NOT_YET: u64 = u64::MAX;

/// How long an input that needs a video output (macOS) may play without one before the start counts as failed: the limit
/// of the built-in video player and GIF renderer.
pub const FIRST_FRAME_LIMIT: Duration = Duration::from_secs(8);

/// How long ending a player waits on macOS for libVLC's stop and releases before the renderer goes on without them.
pub const STOP_LIMIT: Duration = Duration::from_secs(5);

/// Whether the file at `source` starts as a GIF. A source that cannot be read is left to libVLC, which says why.
fn starts_as_gif(source: &CStr) -> bool {
    let mut head = [0; 6];
    source
        .to_str()
        .is_ok_and(|path| File::open(path).is_ok_and(|mut file| file.read_exact(&mut head).is_ok() && is_gif(&head)))
}

fn elapsed_ms(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// The libVLC event types the player listens to. The volume only on macOS (`Shared::audio_unit_reported`): elsewhere the
/// player sets it whether or not it differs, so an event that asks for that would come back for ever.
const EVENTS: &[c_int] = &[
    sys::libvlc_event_e_libvlc_MediaPlayerPlaying,
    sys::libvlc_event_e_libvlc_MediaPlayerVout,
    sys::libvlc_event_e_libvlc_MediaPlayerTimeChanged,
    sys::libvlc_event_e_libvlc_MediaPlayerLengthChanged,
    sys::libvlc_event_e_libvlc_MediaPlayerESAdded,
    sys::libvlc_event_e_libvlc_MediaPlayerPaused,
    sys::libvlc_event_e_libvlc_MediaPlayerEndReached,
    sys::libvlc_event_e_libvlc_MediaPlayerEncounteredError,
    #[cfg(target_os = "macos")]
    sys::libvlc_event_e_libvlc_MediaPlayerAudioVolume,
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
                shared.video_out();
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
        sys::libvlc_event_e_libvlc_MediaPlayerEndReached => shared.end_reached(),
        sys::libvlc_event_e_libvlc_MediaPlayerEncounteredError => shared.error(),
        sys::libvlc_event_e_libvlc_MediaPlayerAudioVolume => shared.audio_unit_reported(),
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

/// What one try of the libvlccore loop path came to ([`LoopControl::record`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoopTry {
    /// The input that plays took the repeat count: it reads back what was set.
    Took,
    /// It did not: the path is off from now on, and this try said so in the log.
    TurnedOff,
    /// It did not, and the path was off already.
    Off,
}

/// Whether a Loop Mode change during a pass may set the repeat count of the input that plays through libvlccore (D-047,
/// [`crate::vlccore`]). Off when the core library lacks the functions, and from the first count that does not read
/// back; a change during a pass then builds a new media, as without the functions.
struct LoopControl {
    usable: AtomicBool,
}

impl LoopControl {
    /// The path of a player whose core functions were resolved (`resolved`) or not.
    fn new(resolved: bool) -> Self {
        Self {
            usable: AtomicBool::new(resolved),
        }
    }

    /// Whether a change during a pass tries the path.
    fn usable(&self) -> bool {
        self.usable.load(Ordering::Acquire)
    }

    /// Takes the outcome of one try that asked for `asked` (`None`: no core functions). A count that did not hold turns the
    /// path off for good, with one warning.
    fn record(&self, write: Option<ChildrenWrite>, asked: i64) -> LoopTry {
        if write.is_some_and(ChildrenWrite::took) {
            return LoopTry::Took;
        }
        if self.usable.swap(false, Ordering::AcqRel) {
            let (held, refused) = write.map_or((0, 0), |write| (write.held, write.refused));
            tracing::warn!(
                asked,
                held,
                refused,
                "libvlccore loop control unavailable, Loop Mode changes rebuild the media"
            );
            LoopTry::TurnedOff
        } else {
            LoopTry::Off
        }
    }
}

/// The lock of what the commands change (see the module docs). A command takes it with [`Commands::lock`] and holds it for
/// its whole libVLC work, so changes apply in order. The surface's thread and the clock thread only try it
/// ([`Commands::try_lock`]) and leave what they wanted to the clock thread's next wait, which the end of the command cuts
/// short.
struct Commands<T> {
    state: Mutex<T>,
    /// Set by a try that found the lock taken: whoever holds it wakes the clock thread once it is free.
    refused: AtomicBool,
    wake: Sender<()>,
}

impl<T> Commands<T> {
    fn new(state: T, wake: Sender<()>) -> Self {
        Self {
            state: Mutex::new(state),
            refused: AtomicBool::new(false),
            wake,
        }
    }

    /// Waits for the lock: only for a command, on a thread that neither owns the surface nor is joined by that one, and
    /// for the start on the surface's thread, while nobody else has the player.
    fn lock(&self) -> Held<'_, T> {
        self.held(self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The lock when it is free, else `None` at once; the clock thread is then woken when it is free.
    fn try_lock(&self) -> Option<Held<'_, T>> {
        let state = self.free().or_else(|| {
            // Tried again once the flag is set: a holder that let go in between did not see it.
            self.refused.store(true, Ordering::SeqCst);
            self.free()
        })?;
        Some(self.held(state))
    }

    fn free(&self) -> Option<MutexGuard<'_, T>> {
        match self.state.try_lock() {
            Ok(state) => Some(state),
            Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }

    fn held<'a>(&'a self, state: MutexGuard<'a, T>) -> Held<'a, T> {
        Held {
            state,
            _after: WakeRefused {
                refused: &self.refused,
                wake: &self.wake,
            },
        }
    }

    fn get_mut(&mut self) -> &mut T {
        self.state.get_mut().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The state while its lock is held.
struct Held<'a, T> {
    state: MutexGuard<'a, T>,
    /// Dropped after the guard (fields go in their order), so the lock is free when the clock thread is woken.
    _after: WakeRefused<'a>,
}

impl<T> Deref for Held<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.state
    }
}

impl<T> DerefMut for Held<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.state
    }
}

/// Wakes the clock thread when dropped, if the lock was refused to someone meanwhile.
struct WakeRefused<'a> {
    refused: &'a AtomicBool,
    wake: &'a Sender<()>,
}

impl Drop for WakeRefused<'_> {
    fn drop(&mut self) {
        if self.refused.swap(false, Ordering::SeqCst) {
            // A closed channel means the engine is going away.
            let _ = self.wake.send(());
        }
    }
}

/// What the commands change, behind [`Commands`].
struct State {
    media: MediaPtr,
    source: CString,
    /// Whether Loop Mode is on.
    looping: bool,
    /// Whether the media the player holds repeats (`:input-repeat`): what an input opened from it again does (a Heavy
    /// resume). A Loop Mode change during a pass sets the repeat of the input instead, so this can differ from `looping`.
    media_loops: bool,
    /// Whether the input that plays repeats: the repeat of its media, or the count set on the input since
    /// ([`Player::set_input_repeat`]). It differs from `looping` only where that count could not be set: while Loop Mode
    /// was turned on during a pass of an input that does not repeat, that pass plays to its end, and then the clock
    /// thread plays a repeating media from the start ([`Player::wait_event`]).
    input_loops: bool,
    /// Whether the held media opens at a position (`:start-time`). libVLC sends every repeat of such an input back to
    /// that position, so its repeat is never turned on, and a Heavy resume opens a new media.
    starts_late: bool,
    hardware_decoding: bool,
    stretch: Stretch,
    /// Whether this player plays sound: only the master clock does (D-02).
    audio_on: bool,
    /// Whether the page mute is on (the audio controller's mute: a follower, a wallpaper volume of 0). It switches the
    /// audio track off, so nothing stays muted when the renderer ends (D-045).
    page_muted: bool,
    /// The wallpaper's level, 0 to 100, which the player's own volume carries where no audio session does (macOS).
    level: u8,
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
    /// Shared with the thread that ends a player on macOS, so the library stays loaded as long as it runs.
    vlc: Arc<Vlc>,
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
    state: Commands<State>,
    /// The size in pixels of the view libVLC draws in, which the stretch arguments follow (DESK-05), as [`packed`] makes it.
    /// Outside the state, because the surface's thread sets it and must not wait for the lock.
    size: AtomicU64,
    /// Set while libVLC has not been given the newest size.
    size_dirty: AtomicBool,
    /// Whether the wallpaper is paused (Light and Heavy alike).
    paused: AtomicBool,
    /// Whether a Loop Mode change during a pass sets the repeat count of the input that plays.
    loop_control: LoopControl,
    /// The view of the surface libVLC draws in. libVLC has its address only and retains it anew for each video output it
    /// opens, and the surface can go first: when a failed start ends the renderer, another thread still has the player,
    /// and a stop that takes longer than [`STOP_LIMIT`] goes on after it. So the view stays until libVLC is gone.
    #[cfg(target_os = "macos")]
    view: Option<Retained<AnyObject>>,
}

// SAFETY: the raw pointers are libVLC objects that are only freed in `Drop`, and libVLC's player API may be called from
// any thread (the callbacks are the only place it must not be). The pointers are never exposed. The view (macOS) is only
// retained and released, the release on the main thread alone.
unsafe impl Send for Player {}
// SAFETY: see `Send`; every call goes through libVLC's own locking, and what the commands change through the state's lock.
unsafe impl Sync for Player {}

fn start_failure(reason: impl Into<String>) -> EngineError {
    EngineError::Start { reason: reason.into() }
}

impl Player {
    /// Builds the instance, media and player, attaches the events and starts playing in the window `wid` (on macOS the
    /// surface's `NSView`, and then this runs on the main thread, after [`crate::loader::set_plugin_folder`]). The sound is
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
        let mut shared = Shared::new(wake.clone());
        // A player without a window (the crate's tests) has dummy outputs, which answer like real ones.
        shared.needs_video_out = cfg!(target_os = "macos");
        let shared = Arc::new(shared);
        let source =
            CString::new(source).map_err(|_| start_failure("the wallpaper's file name holds a NUL character"))?;
        let loop_control = LoopControl::new(vlc.core.is_some());
        let mut player = Self {
            vlc: Arc::new(vlc),
            instance: ptr::null_mut(),
            player: ptr::null_mut(),
            manager: ptr::null_mut(),
            attached: Vec::new(),
            data: Arc::into_raw(Arc::clone(&shared)),
            shared,
            events: Mutex::new(events),
            state: Commands::new(
                State {
                    media: MediaPtr(ptr::null_mut()),
                    source,
                    looping: settings.looping,
                    media_loops: settings.looping,
                    input_loops: settings.looping,
                    starts_late: false,
                    hardware_decoding: settings.hardware_decoding,
                    stretch: settings.stretch,
                    audio_on: false,
                    page_muted: false,
                    level: settings.volume.min(100),
                    released: None,
                    adjust_enabled: false,
                    set_speed: None,
                },
                wake,
            ),
            size: AtomicU64::new(packed(size)),
            size_dirty: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            loop_control,
            #[cfg(target_os = "macos")]
            view: None,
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
        for &event in EVENTS {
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
            player.set_output(wid);
        }
        // SAFETY: `player` is live. The wallpaper takes no input: the desktop's own windows do.
        unsafe {
            player.vlc.api.libvlc_video_set_key_input(player.player, 0);
            player.vlc.api.libvlc_video_set_mouse_input(player.player, 0);
        }
        // Nobody else has the player yet, so the lock is free.
        player.begin(&mut player.state.lock(), None)?;
        // Whether libvlccore's functions are there; the first count that does not read back turns the path off with a
        // warning ([`LoopControl::record`]).
        tracing::info!(available = player.loop_control.usable(), "libvlccore loop control");
        Ok(player)
    }

    /// Gives libVLC the window it draws in: on Windows a window handle, on macOS the surface's `NSView`, whose address
    /// the surface exposed. libVLC exports both setters on every system, and each is called on its own system only.
    /// Linux has no desktop surface yet, so there is nothing to give.
    fn set_output(&mut self, wid: u64) {
        #[cfg(windows)]
        // SAFETY: `player` is live; the window handle is the surface's, which outlives the player.
        unsafe {
            self.vlc
                .api
                .libvlc_media_player_set_hwnd(self.player, wid as usize as *mut c_void);
        }
        #[cfg(target_os = "macos")]
        {
            let view = ptr::with_exposed_provenance_mut::<AnyObject>(wid as usize);
            // SAFETY: `wid` is the exposed address of the view the desktop surface owns, which is alive while the engine
            // starts (null gives `None`).
            self.view = unsafe { Retained::retain(view) };
            // SAFETY: `player` is live, and `view` is kept alive above until libVLC has let go of the player.
            unsafe { self.vlc.api.libvlc_media_player_set_nsobject(self.player, view.cast()) };
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        let _ = wid;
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

    /// A new media of the state's file with the options of its loop and decoder settings, opening at `start_ms` when it
    /// is given (only for a media that does not repeat, see [`crate::options::start_option`]).
    fn new_media(&self, state: &State, start_ms: Option<i64>) -> Result<*mut sys::libvlc_media_t, EngineError> {
        // SAFETY: `instance` is live and `source` is a NUL-terminated UTF-8 path.
        let media = unsafe { self.vlc.api.libvlc_media_new_path(self.instance, state.source.as_ptr()) };
        if media.is_null() {
            return Err(start_failure(format!(
                "libVLC could not open the file: {}",
                self.last_error()
            )));
        }
        let start = start_ms.filter(|_| !state.looping).map(start_option);
        let gif = starts_as_gif(&state.source);
        for option in media_options(state.looping, state.hardware_decoding, gif)
            .into_iter()
            .chain(start)
        {
            let Ok(option) = CString::new(option) else {
                continue;
            };
            // SAFETY: `media` is live and `option` is a NUL-terminated string libVLC copies.
            unsafe { self.vlc.api.libvlc_media_add_option(media, option.as_ptr()) };
        }
        Ok(media)
    }

    /// Plays the state's file from the start, or from `position_ms`, on the same player: the media is built again with the
    /// current options (the repeat count is fixed when a media is created), the stretch, the sound and a held pause carry
    /// over. The player is not stopped first: `set_media` ends the old input (no event of it comes after the call) but
    /// keeps libVLC's video output and its window, which go on showing the last picture until the new input's first one.
    /// A stop destroys them, and the new window stayed black until a new video output showed its first picture (about
    /// 1.3 s on the maintainer's machine; debug libvlc-loop-and-resume-black). A media that does not repeat opens at
    /// the position (`:start-time`), so neither the start of the file nor a seek is seen; a repeating one starts at the
    /// start and seeks there, because libVLC sends every repeat back to the start time.
    fn begin(&self, state: &mut State, position_ms: Option<i64>) -> Result<(), EngineError> {
        let position_ms = position_ms.filter(|ms| *ms > 0);
        let start_ms = position_ms.filter(|_| !state.looping);
        let follows_an_input = !state.media.0.is_null();
        self.replace_media(state, start_ms)?;
        if follows_an_input {
            // The old input ended in `set_media`, its audio unit with it.
            self.shared.audio_unit_goes();
        }
        state.input_loops = state.looping;
        self.shared.reset();
        self.shared.audio_waits.store(follows_an_input, Ordering::Release);
        self.apply_stretch(state);
        if let Some(ms) = position_ms {
            self.shared.hold(ms);
        }
        // SAFETY: `player` is live and has its media.
        if unsafe { self.vlc.api.libvlc_media_player_play(self.player) } != 0 {
            self.shared.unhold();
            return Err(start_failure(format!(
                "libVLC could not start playing: {}",
                self.last_error()
            )));
        }
        if self.shared.audio_ready() {
            self.apply_sound(state);
        } else {
            // The clock thread applies it once the new input has its video output (`Shared::audio_waits`).
            self.shared.audio_dirty.store(true, Ordering::Release);
        }
        self.apply_set_speed(state);
        if let Some(ms) = position_ms.filter(|_| start_ms.is_none()) {
            self.seek_when_ready(ms);
        }
        if self.paused.load(Ordering::Acquire) {
            // SAFETY: `player` is live.
            unsafe { self.vlc.api.libvlc_media_player_set_pause(self.player, 1) };
        }
        Ok(())
    }

    /// Gives the player a new media of the state's file with the current loop and decoder options, opening at `start_ms`
    /// when it is given and the media does not repeat. `set_media` ends the old input; the new one starts with the next
    /// play.
    fn replace_media(&self, state: &mut State, start_ms: Option<i64>) -> Result<(), EngineError> {
        let media = self.new_media(state, start_ms)?;
        // SAFETY: `player` and `media` are live; the player takes its own reference to the media and ends the old input.
        unsafe { self.vlc.api.libvlc_media_player_set_media(self.player, media) };
        let old = std::mem::replace(&mut state.media, MediaPtr(media));
        if !old.0.is_null() {
            // SAFETY: the old media is live and released once; the player let go of it in `set_media`.
            unsafe { self.vlc.api.libvlc_media_release(old.0) };
        }
        state.media_loops = state.looping;
        state.starts_late = start_ms.is_some() && !state.looping;
        Ok(())
    }

    /// Sets the repeat count of the input that plays now to what Loop Mode asks for: libVLC reads it at the end of every
    /// pass, so the pass that plays goes on and only its end changes (`crate::vlccore`). Whether the input took it, read
    /// back; when it did not (no core functions, no input, another value read back), the caller builds a new media
    /// instead, and from the first such try on every change does ([`LoopControl`]).
    fn set_input_repeat(&self, looping: bool) -> bool {
        if !self.loop_control.usable() {
            return false;
        }
        let count = i64::from(if looping { REPEAT } else { 0 });
        let write = self.vlc.core.as_ref().map(|core| {
            // SAFETY: `player` is live for as long as `self`. A `libvlc_media_player_t` begins with
            // `VLC_COMMON_MEMBERS` (lib/media_player_internal.h of libVLC 3.0), so it is the VLC object its input is
            // created under (`input_Create(p_mi, ...)` in lib/media_player.c); of its children only the input has an
            // `input-repeat`.
            unsafe { core.set_children_integer(self.player.cast(), c"input-repeat", count) }
        });
        self.loop_control.record(write, count) == LoopTry::Took
    }

    /// Sets the aspect ratio, the crop and the scale the stretch mode asks for on the surface's size (DESK-05).
    fn apply_stretch(&self, state: &State) {
        let args = stretch_args(state.stretch, unpacked(self.size.load(Ordering::SeqCst)));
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
    /// off, so it opens no audio stream (D-02, D-045). libVLC's own volume is [`own_volume`]: on Windows it stays at 100,
    /// because there it is the volume of the process's audio session (measured in plan 04-74: libVLC volume 30 gave a
    /// session level of 0.027), which the renderer's audio controller sets for the whole process tree; the level is never a
    /// session mute (D-045). On macOS it carries the level.
    fn apply_sound(&self, state: &State) {
        let audible = state.audio_on && !state.page_muted;
        let track = self.audio_track();
        let first = if audible && track < 0 {
            self.first_audio_track()
        } else {
            None
        };
        // What a session carries is set every time, as before; only the player's own level looks at what is there.
        let own = cfg!(target_os = "macos").then(|| OwnVolume {
            now: self.volume(),
            unit_gone: self.shared.audio_unit_gone.load(Ordering::Acquire),
        });
        for call in sound_calls(audible, state.level, track, first, own) {
            match call {
                SoundCall::Track(id) => {
                    // The unit that is there goes with its track, and a track that is turned on gets a new one.
                    self.shared.audio_unit_goes();
                    // SAFETY: `player` is live for as long as `self`.
                    unsafe { self.vlc.api.libvlc_audio_set_track(self.player, id) };
                }
                SoundCall::Volume(volume) => {
                    // SAFETY: as above.
                    unsafe { self.vlc.api.libvlc_audio_set_volume(self.player, volume) };
                }
            }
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

    /// Pauses or resumes. A Heavy pause remembers the position, stops the player (the decoder, the video output and
    /// libVLC's windows go) and the resume plays again and seeks to it; no process is suspended (PLAY-05, D-22, D-044).
    /// libVLC's new windows show black and the start of the file before the seek lands, under the frame the surface holds
    /// above the engine's window; the first frame is announced once libVLC plays past the position.
    ///
    /// # Errors
    /// When the resume cannot start playing again; the file stays released and the next resume tries again.
    pub fn set_paused(&self, paused: bool, heavy: bool) -> Result<(), EngineError> {
        let mut state = self.state.lock();
        if paused {
            if state.released.is_none() {
                // SAFETY: `player` is live.
                unsafe { self.vlc.api.libvlc_media_player_set_pause(self.player, 1) };
            }
            self.paused.store(true, Ordering::Release);
            if heavy && state.released.is_none() {
                let position_ms = self.current_position_ms();
                // SAFETY: `player` is live.
                unsafe { self.vlc.api.libvlc_media_player_stop(self.player) };
                self.shared.reset();
                // The stop ended the audio output itself, and the next one starts without a unit.
                self.shared.audio_unit_gone.store(false, Ordering::Release);
                state.released = Some(Released { position_ms });
                tracing::info!(position = seconds(position_ms.unwrap_or(0)), "heavy pause");
            }
            self.shared.wake();
            return Ok(());
        }
        // A pause that held before the first picture does not count against the wait for the video output.
        self.shared.waits_from(elapsed_ms(self.shared.base));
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

    /// Plays the stopped media again and seeks to where the Heavy pause stopped it. A media whose repeat no longer matches
    /// Loop Mode (it was changed on the input before the pause) or that opens at a position is built again first; the stop
    /// left no video output to keep.
    fn resume_released(&self, state: &mut State, released: Released) -> Result<(), EngineError> {
        if state.media_loops != state.looping || state.starts_late {
            self.replace_media(state, None)?;
        }
        state.input_loops = state.media_loops;
        self.shared.reset();
        self.apply_stretch(state);
        let position_ms = released.position_ms.filter(|ms| *ms > 0);
        if let Some(ms) = position_ms {
            self.shared.hold(ms);
        }
        // SAFETY: `player` is live and still has its media.
        if unsafe { self.vlc.api.libvlc_media_player_play(self.player) } != 0 {
            self.shared.unhold();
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
    /// hundred milliseconds in practice, three seconds at most) for the length to be known, then seeks. It does not
    /// announce the first picture: libVLC answers the seek with its own time at once (`get_time` and a time event, in the
    /// same millisecond as the call) while the new input still shows black or the start of the file, so the picture is
    /// announced by the first time event past the position ([`Shared::time_changed`]).
    fn seek_when_ready(&self, position_ms: i64) {
        const STEP: Duration = Duration::from_millis(20);
        let asked = Instant::now();
        let deadline = asked + Duration::from_secs(3);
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
            // An error is a failed start (`start_failure`), and the end announces its last picture itself.
            if state == sys::libvlc_state_t_libvlc_Error || state == sys::libvlc_state_t_libvlc_Ended {
                return;
            }
            thread::sleep(STEP);
        }
        // SAFETY: `player` is live; the input is playing, so the seek is taken.
        unsafe { self.vlc.api.libvlc_media_player_set_time(self.player, position_ms) };
        tracing::info!(
            target = seconds(position_ms),
            waited_ms = u64::try_from(asked.elapsed().as_millis()).unwrap_or(u64::MAX),
            "vlc seek asked"
        );
    }

    /// Mutes or unmutes the page: the audio track goes off or on again, whatever the role (the audio controller's mute of a
    /// follower and of a wallpaper volume of 0, D-045). No audio session is ever muted.
    ///
    /// # Errors
    /// Never today; the result keeps the shape of the engine trait.
    pub fn set_page_mute(&self, muted: bool) -> Result<(), EngineError> {
        let mut state = self.state.lock();
        state.page_muted = muted;
        if state.released.is_none() && self.shared.audio_ready() {
            self.apply_sound(&state);
        }
        // Applied again (or first) by the clock thread once the input has its tracks and its video output.
        self.shared.audio_dirty.store(true, Ordering::Release);
        Ok(())
    }

    /// Sets the wallpaper's level (0 to 100) that the player's own volume carries where no audio session does (macOS).
    /// libVLC forgets a volume set before its audio output exists, so it is applied again with every new input.
    ///
    /// # Errors
    /// Never today; the result keeps the shape of the engine trait.
    pub fn set_volume(&self, level: u8) -> Result<(), EngineError> {
        let mut state = self.state.lock();
        state.level = level.min(100);
        if state.released.is_none() && self.shared.audio_ready() {
            self.apply_sound(&state);
        }
        self.shared.audio_dirty.store(true, Ordering::Release);
        Ok(())
    }

    /// The volume libVLC's audio output reports, 100 being full, or -1 without an audio output.
    #[must_use]
    pub fn volume(&self) -> i32 {
        // SAFETY: `player` is live for as long as `self`.
        unsafe { self.vlc.api.libvlc_audio_get_volume(self.player) }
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
        let mut state = self.state.lock();
        state.audio_on = on;
        if state.released.is_none() && self.shared.audio_ready() {
            self.apply_sound(&state);
        }
        // The track list may not exist yet, and a rebuilt input's video output may not either (`Shared::audio_waits`):
        // the clock thread applies it again once they do.
        self.shared.audio_dirty.store(true, Ordering::Release);
        Ok(())
    }

    /// Sets the loop (PLAY-01). libVLC fixes an input's repeat when it creates the input from its media (`:input-repeat`),
    /// so:
    /// - during a pass, the repeat count of the input that plays is set ([`Player::set_input_repeat`]): turned off, the
    ///   pass plays on to its end and its last picture stays; turned on, the pass wraps to the start when it ends. No new
    ///   media, so nothing of the picture changes now;
    /// - turned on after the end, a repeating media plays from the start at once (the legacy `SetLoop`);
    /// - while a Heavy pause holds the player stopped, the media is built for the resume, which seeks in it.
    ///
    /// Where the input's count cannot be set, a change during a pass falls back to a new media: turned off, a media that
    /// does not repeat opens where the pass is (`:start-time`); turned on, the pass plays out and the clock thread then
    /// plays a repeating media from the start ([`Player::wait_event`]). No new media stops the player, so libVLC's last
    /// picture stays until the new input's first one ([`Player::begin`]).
    ///
    /// # Errors
    /// When libVLC cannot play the rebuilt media.
    pub fn set_loop(&self, looping: bool) -> Result<(), EngineError> {
        let mut state = self.state.lock();
        if state.looping == looping {
            return Ok(());
        }
        state.looping = looping;
        if state.released.is_some() {
            // A stopped player with a new media stays stopped until the resume plays it from the kept position.
            if state.media_loops != looping {
                self.replace_media(&mut state, None)?;
            }
            return Ok(());
        }
        if self.shared.ended.load(Ordering::Acquire) {
            if looping {
                tracing::info!("loop turned on after the end, playing the video from its start");
                return self.begin(&mut state, None);
            }
            return Ok(());
        }
        if state.input_loops == looping {
            // Turned back before the pass that plays ended: the input already does what is asked.
            return Ok(());
        }
        // An input that opened at a position repeats from that position, so its repeat is never turned on.
        if !(looping && state.starts_late) && self.set_input_repeat(looping) {
            state.input_loops = looping;
            tracing::info!(looping, "loop changed on the playing input, the pass plays on");
            return Ok(());
        }
        if looping {
            tracing::info!("loop turned on during the pass, the video plays again from its start when the pass ends");
            return Ok(());
        }
        let position_ms = self.current_position_ms();
        self.begin(&mut state, position_ms)
    }

    /// Where the input plays now in milliseconds: libVLC's time once the first picture was shown, before that the position
    /// a start or seek is on its way to, or `None`.
    fn current_position_ms(&self) -> Option<i64> {
        if self.has_started() {
            // SAFETY: `player` is live for as long as `self`.
            let ms = unsafe { self.vlc.api.libvlc_media_player_get_time(self.player) };
            return (ms >= 0).then_some(ms);
        }
        self.shared.hold_target()
    }

    /// The input ended with Loop Mode on: the mode was turned on during a pass whose repeat could not be set, or the input
    /// used up its [`REPEAT`] repeats, which a file of one second does in 18 hours. A repeating media plays from the start,
    /// as the legacy app does at every `EndReached`. An input that ended without a picture is not played again and again.
    /// Runs on the clock thread, because a libVLC callback must not call libVLC; the end's last picture stays until the new
    /// first one.
    fn loop_after_the_pass(&self) {
        // A command at work may start a new input by itself; the next wait looks again.
        let Some(mut state) = self.state.try_lock() else {
            return;
        };
        if !state.looping || state.released.is_some() || !self.has_ended() || !self.has_started() {
            return;
        }
        tracing::info!("the input ended with Loop Mode on, playing the video again from its start");
        if let Err(error) = self.begin(&mut state, None) {
            tracing::warn!(%error, "the video cannot be played again from its start");
        }
    }

    /// Sets how the picture is fitted to the surface (DESK-05).
    ///
    /// # Errors
    /// Never today; the result keeps the shape of the engine trait.
    pub fn set_stretch(&self, stretch: Stretch) -> Result<(), EngineError> {
        let mut state = self.state.lock();
        state.stretch = stretch;
        self.apply_stretch(&state);
        Ok(())
    }

    /// The view libVLC draws in changed size: the stretch arguments follow it (libVLC's own window follows its parent).
    /// Never waits, for the thread that owns the surface calls it: while a command is at work the clock thread gives
    /// libVLC the size once the command is done.
    pub fn set_size(&self, size: (u32, u32)) {
        let size = packed(size);
        if self.size.swap(size, Ordering::SeqCst) != size {
            self.size_dirty.store(true, Ordering::SeqCst);
            self.follow_size();
        }
    }

    /// Gives libVLC a new size, when there is one and no command is at work.
    fn follow_size(&self) {
        if self.size_dirty.load(Ordering::SeqCst)
            && let Some(state) = self.state.try_lock()
            // Cleared before the size is read, so one that comes meanwhile is applied by the next call.
            && self.size_dirty.swap(false, Ordering::SeqCst)
        {
            self.apply_stretch(&state);
        }
    }

    /// Runs `during` as a command does, with the lock of the state held: what the surface's thread and the clock thread
    /// call meanwhile must come back. For the crate's own tests.
    #[cfg(feature = "test-support")]
    pub fn while_a_command_works<T>(&self, during: impl FnOnce() -> T) -> T {
        let _state = self.state.lock();
        during()
    }

    /// Leaves the input that plays without a repeat, as after the last of its [`REPEAT`], and says whether it took that.
    /// For the crate's own tests: a file takes hours to get there.
    #[cfg(feature = "test-support")]
    pub fn use_up_the_repeats(&self) -> bool {
        let _state = self.state.lock();
        self.set_input_repeat(false)
    }

    /// Whether libVLC has the newest size. For the crate's own tests.
    #[cfg(feature = "test-support")]
    #[must_use]
    pub fn has_taken_the_size(&self) -> bool {
        !self.size_dirty.load(Ordering::SeqCst)
    }

    /// Whether a Loop Mode change during a pass still sets the repeat count of the input that plays, through libvlccore
    /// (D-047): `false` once that did not hold, and such a change then builds a new media.
    #[must_use]
    pub fn loop_control_available(&self) -> bool {
        self.loop_control.usable()
    }

    /// Plays `source` instead of the current file with `settings` (D-26): the player, its window and its sound role stay.
    ///
    /// # Errors
    /// When libVLC cannot open or play the new file.
    pub fn load_source(&self, source: &Path, settings: &PlaybackSettings) -> Result<(), EngineError> {
        let source = CString::new(source.to_string_lossy().as_bytes())
            .map_err(|_| start_failure("the wallpaper's file name holds a NUL character"))?;
        let mut state = self.state.lock();
        state.source = source;
        state.looping = settings.looping;
        state.hardware_decoding = settings.hardware_decoding;
        state.stretch = settings.stretch;
        // A new file replaces the stopped one: there is nothing left to resume.
        state.released = None;
        self.begin(&mut state, None)
    }

    /// The playback position in seconds, or `None` before the first frame and while a command is at work: libVLC answers
    /// under the input lock that command can hold, and the clock thread must not wait for it. The clock thread is then
    /// woken when the command is done.
    #[must_use]
    pub fn position_s(&self) -> Option<f64> {
        let _state = self.state.try_lock()?;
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
        let Some(state) = self.state.try_lock() else {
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
        let mut state = self.state.lock();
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
        let mut state = self.state.lock();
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

    /// Why the file could not be played, once libVLC reported an error before the first frame, or once it played for
    /// [`FIRST_FRAME_LIMIT`] without the video output it needs.
    #[must_use]
    pub fn start_failure(&self) -> Option<String> {
        if self.shared.started.load(Ordering::Acquire) {
            return None;
        }
        if self.shared.failed.load(Ordering::Acquire) {
            return Some(format!("libVLC could not play the file: {}", self.last_error()));
        }
        (!self.is_paused() && self.shared.lacks_video_output(elapsed_ms(self.shared.base))).then(|| {
            format!(
                "libVLC opened no video output within {} s; a Mac without accelerated OpenGL, such as a virtual \
                 machine, cannot show its picture",
                FIRST_FRAME_LIMIT.as_secs()
            )
        })
    }

    /// How many times the position wrapped back to the start so far.
    #[must_use]
    pub fn loop_gen(&self) -> u32 {
        self.shared.loop_gen.load(Ordering::Acquire)
    }

    /// Waits up to `timeout` for something the clock cares about. Only the clock thread calls it: the wait holds the lock of
    /// the event channel, and a second caller hardly ever gets it between two waits of the first. It also applies the
    /// sound settings libVLC could not take before its tracks and audio output existed and a size that came while a command
    /// was at work, and plays a repeating media from the start once an input ends with Loop Mode on (a pass that played
    /// when it was turned on, see [`Player::set_loop`], or the last repeat). It never waits for a command: what is due
    /// stays due and is done by the next call, which the end of the command wakes.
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
        self.follow_size();
        // A rebuilt input's audio switch waits for its video output (`Shared::audio_waits`), whose event wakes this wait.
        if self.shared.audio_ready()
            && self.shared.audio_dirty.load(Ordering::Acquire)
            && let Some(state) = self.state.try_lock()
            && self.shared.audio_dirty.swap(false, Ordering::AcqRel)
            && state.released.is_none()
        {
            self.apply_sound(&state);
        }
        if self.has_ended() {
            self.loop_after_the_pass();
        }
        woken
    }
}

/// libVLC's own volume where the audio session's level carries the wallpaper volume.
const FULL_VOLUME: c_int = 100;

/// libVLC's own volume (0 to 100) for a wallpaper at `level`. Where an audio session carries the level (`has_sessions`,
/// Windows) it is always [`FULL_VOLUME`]. Where none does (macOS) it carries the level while the player is `audible`,
/// as the cube root of it: libVLC cubes its volume (modules/audio_output/auhal.c, `VolumeSet`, sets
/// `kHALOutputParam_Volume` to `volume * volume * volume`; D-047 measured the same cube on Windows), while a session's
/// level is linear, so 30 % sounds as loud as 30 % on Windows.
fn own_volume(has_sessions: bool, audible: bool, level: u8) -> c_int {
    if has_sessions {
        FULL_VOLUME
    } else if audible {
        // Between 0 and 100, so the cast keeps the value.
        ((f64::from(level.min(100)) / 100.0).cbrt() * 100.0).round() as c_int
    } else {
        0
    }
}

/// One libVLC call of [`Player::apply_sound`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SoundCall {
    /// Selects this audio track, -1 for none.
    Track(c_int),
    /// Sets the player's volume.
    Volume(c_int),
}

/// The player's own volume where it carries the level (macOS).
#[derive(Debug, Clone, Copy)]
struct OwnVolume {
    /// What libVLC's output reports now, -1 without one.
    now: c_int,
    /// [`Shared::audio_unit_gone`].
    unit_gone: bool,
}

/// The calls that bring the sound of the input to what is wanted, in their order: `track` is the audio track that is
/// selected, `first` the one to turn on when none is, and `own` the player's own volume, `None` where an audio session
/// carries the level. The own volume is set only where it differs and only on an audio unit that is there: before the track
/// goes, and for a track that is turned on once its new unit has reported itself.
fn sound_calls(
    audible: bool,
    level: u8,
    track: c_int,
    first: Option<c_int>,
    own: Option<OwnVolume>,
) -> impl Iterator<Item = SoundCall> {
    let switch = if audible {
        first.filter(|_| track < 0)
    } else {
        (track >= 0).then_some(-1)
    };
    let wanted = own_volume(own.is_none(), audible, level);
    let due = own.is_none_or(|own| own.now != wanted && !own.unit_gone && !(audible && switch.is_some()));
    let volume = due.then_some(SoundCall::Volume(wanted));
    let (before, after) = if own.is_some() { (volume, None) } else { (None, volume) };
    before.into_iter().chain(switch.map(SoundCall::Track)).chain(after)
}

/// A size in pixels as one number, the width in the upper half, so that one atomic holds it.
fn packed((width, height): (u32, u32)) -> u64 {
    u64::from(width) << 32 | u64::from(height)
}

/// The size [`packed`] made.
fn unpacked(size: u64) -> (u32, u32) {
    ((size >> 32) as u32, size as u32)
}

/// Milliseconds as seconds.
fn seconds(ms: i64) -> f64 {
    ms as f64 / 1000.0
}

/// The libVLC objects of a player, to be stopped and released in the order libVLC wants.
struct Teardown {
    /// Keeps the library loaded while its functions run.
    vlc: Arc<Vlc>,
    player: *mut sys::libvlc_media_player_t,
    media: *mut sys::libvlc_media_t,
    instance: *mut sys::libvlc_instance_t,
}

// SAFETY: the pointers are owned by this value alone (the player let go of them), and libVLC's API may be called from
// any thread.
unsafe impl Send for Teardown {}

impl Teardown {
    fn run(self) {
        if !self.player.is_null() {
            // SAFETY: `player` is live and released once, below.
            unsafe { self.vlc.api.libvlc_media_player_stop(self.player) };
            // SAFETY: as above; nothing uses the player afterwards.
            unsafe { self.vlc.api.libvlc_media_player_release(self.player) };
        }
        if !self.media.is_null() {
            // SAFETY: `media` is live and released once.
            unsafe { self.vlc.api.libvlc_media_release(self.media) };
        }
        if !self.instance.is_null() {
            // SAFETY: `instance` is live and released once, after the player and media that belong to it.
            unsafe { self.vlc.api.libvlc_release(self.instance) };
        }
    }
}

/// Ends a player's libVLC objects on the calling thread. `true` once it is done.
#[cfg(not(target_os = "macos"))]
fn end(teardown: Teardown) -> bool {
    teardown.run();
    true
}

/// How many of the threads that stop libVLC for the main thread have not ended yet.
#[cfg(target_os = "macos")]
static STOPS_AT_WORK: AtomicUsize = AtomicUsize::new(0);

/// How many stops of libVLC still run, those that went on after their [`STOP_LIMIT`] included. For the crate's own tests:
/// only this tells a stop that was slow from one that never ends.
#[cfg(all(target_os = "macos", feature = "test-support"))]
#[must_use]
pub fn stops_at_work() -> usize {
    STOPS_AT_WORK.load(Ordering::Acquire)
}

/// Ends a player's libVLC objects. On the main thread they end on a helper thread while the main run loop turns, because
/// libVLC's video output dispatches to the main thread as it closes (and, while it keeps failing to open, without end):
/// a stop on the main thread can then never return. `false` when that thread is not done after [`STOP_LIMIT`]; it is left
/// behind and the process goes on ending. Any other thread ends them itself.
#[cfg(target_os = "macos")]
fn end(teardown: Teardown) -> bool {
    use objc2_core_foundation::{CFRunLoop, CFRunLoopRunResult, kCFRunLoopDefaultMode};

    if MainThreadMarker::new().is_none() {
        teardown.run();
        return true;
    }
    let done = Arc::new(AtomicBool::new(false));
    let told = Arc::clone(&done);
    let started = Instant::now();
    STOPS_AT_WORK.fetch_add(1, Ordering::AcqRel);
    let spawned = thread::Builder::new().name("vlc-stop".to_owned()).spawn(move || {
        teardown.run();
        if started.elapsed() >= STOP_LIMIT {
            tracing::info!(elapsed_ms = elapsed_ms(started), "libVLC stopped after its limit");
        }
        STOPS_AT_WORK.fetch_sub(1, Ordering::AcqRel);
        told.store(true, Ordering::Release);
    });
    if let Err(error) = spawned {
        STOPS_AT_WORK.fetch_sub(1, Ordering::AcqRel);
        tracing::warn!(%error, "cannot start the thread that stops libVLC, the player is left to the end of the process");
        return false;
    }
    while !done.load(Ordering::Acquire) {
        if started.elapsed() >= STOP_LIMIT {
            tracing::warn!(
                limit_s = STOP_LIMIT.as_secs(),
                "libVLC did not stop in time, the player is left to the end of the process"
            );
            return false;
        }
        // SAFETY: a constant of CoreFoundation, set before any code of the process runs and never written again.
        let mode = unsafe { kCFRunLoopDefaultMode };
        // A run loop with nothing to wait for returns at once; the wait is made up so this does not spin.
        if CFRunLoop::run_in_mode(mode, 0.01, false) == CFRunLoopRunResult::Finished {
            thread::sleep(Duration::from_millis(10));
        }
    }
    tracing::debug!(
        elapsed_ms = elapsed_ms(started),
        "libVLC stopped while the main run loop turned"
    );
    true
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
        let media = std::mem::replace(&mut self.state.get_mut().media, MediaPtr(ptr::null_mut()));
        let ended = end(Teardown {
            vlc: Arc::clone(&self.vlc),
            player: std::mem::replace(&mut self.player, ptr::null_mut()),
            media: media.0,
            instance: std::mem::replace(&mut self.instance, ptr::null_mut()),
        });
        if !ended {
            // libVLC may still run in the thread left behind: the library is never unloaded then.
            std::mem::forget(Arc::clone(&self.vlc));
        }
        #[cfg(target_os = "macos")]
        if let Some(view) = self.view.take()
            && (!ended || MainThreadMarker::new().is_none())
        {
            // Never released: the libVLC left behind may still use it, or this is not the thread AppKit frees views on.
            // In every other case it is released here, after libVLC and on the main thread.
            std::mem::forget(view);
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

    fn commands() -> (Commands<u32>, Receiver<()>) {
        let (wake, woken) = mpsc::channel();
        (Commands::new(0, wake), woken)
    }

    #[test]
    fn a_try_never_waits_for_a_command_and_the_end_of_the_command_wakes_the_clock() {
        let (commands, woken) = commands();
        let mut command = commands.lock();
        *command = 7;

        // On the thread that holds the lock, a call that waited would never come back.
        assert!(commands.try_lock().is_none(), "a command is at work");
        assert!(commands.try_lock().is_none());
        assert!(woken.try_recv().is_err(), "the command still works");
        drop(command);

        assert!(woken.try_recv().is_ok(), "what was left undone is due now");
        assert!(woken.try_recv().is_err(), "one wake covers every refused try");
        assert_eq!(commands.try_lock().as_deref(), Some(&7));
    }

    #[test]
    fn a_lock_nobody_was_refused_wakes_nobody() {
        // Else the clock thread's own tries would wake it for ever.
        let (commands, woken) = commands();

        drop(commands.lock());
        drop(commands.try_lock().expect("free"));

        assert!(woken.try_recv().is_err());
    }

    #[test]
    fn a_command_that_panicked_leaves_the_lock_usable() {
        let (commands, _woken) = commands();
        let commands = Arc::new(commands);
        let panicking = Arc::clone(&commands);
        let ended = thread::spawn(move || {
            let _state = panicking.lock();
            panic!("expected by the test");
        })
        .join();
        assert!(ended.is_err());

        assert!(commands.try_lock().is_some(), "as before for a command");
        drop(commands.lock());
    }

    #[test]
    fn a_size_survives_its_packing() {
        for size in [(0, 0), (1920, 1080), (7680, 4320), (1, u32::MAX), (u32::MAX, 1)] {
            assert_eq!(unpacked(packed(size)), size);
        }
        assert_ne!(packed((1920, 1080)), packed((1080, 1920)));
    }

    #[test]
    fn a_volume_reaches_the_player_where_no_session_carries_it() {
        // Without a session the player's own volume carries the level. libVLC cubes it, so it gets the cube root.
        for (level, volume) in [(100, 100), (50, 79), (30, 67), (1, 22), (0, 0)] {
            assert_eq!(own_volume(false, true, level), volume, "level {level}");
        }
        for level in 0..=100_u8 {
            let heard = (f64::from(own_volume(false, true, level)) / 100.0).powi(3);
            let wanted = f64::from(level) / 100.0;
            assert!((heard - wanted).abs() <= 0.015, "level {level} is heard as {heard}");
            assert_eq!(own_volume(false, false, level), 0, "a follower or a muted player");
            for audible in [false, true] {
                assert_eq!(
                    own_volume(true, audible, level),
                    FULL_VOLUME,
                    "a session carries the level"
                );
            }
        }
        assert_eq!(own_volume(false, true, 255), 100);
    }

    fn calls(audible: bool, track: c_int, first: Option<c_int>, own: Option<OwnVolume>) -> Vec<SoundCall> {
        sound_calls(audible, 30, track, first, own).collect()
    }

    #[test]
    fn where_a_session_carries_the_level_the_track_is_switched_and_the_full_volume_set_every_time() {
        let full = SoundCall::Volume(FULL_VOLUME);

        assert_eq!(calls(true, -1, Some(2), None), [SoundCall::Track(2), full]);
        assert_eq!(calls(true, -1, None, None), [full], "no track is known yet");
        assert_eq!(calls(true, 2, None, None), [full]);
        assert_eq!(calls(false, 2, None, None), [SoundCall::Track(-1), full]);
        assert_eq!(calls(false, -1, None, None), [full]);
    }

    #[test]
    fn the_players_own_volume_is_set_only_where_it_differs_and_on_an_audio_unit_that_is_there() {
        // A level of 30 is 67 on libVLC's scale.
        let there = |now| Some(OwnVolume { now, unit_gone: false });
        let gone = |now| Some(OwnVolume { now, unit_gone: true });

        // A follower's start: silent before its first unit, then the track goes, and nothing is set again after that.
        assert_eq!(calls(false, -1, None, there(100)), [SoundCall::Volume(0)]);
        assert_eq!(calls(false, 1, None, there(0)), [SoundCall::Track(-1)]);
        assert_eq!(calls(false, -1, None, gone(0)), []);

        // Muted while it sounds: the volume while the unit is there, then the track.
        assert_eq!(
            calls(false, 1, None, there(67)),
            [SoundCall::Volume(0), SoundCall::Track(-1)]
        );

        // Turned on again: the old unit is gone, so the volume waits for the new one.
        assert_eq!(calls(true, -1, Some(1), gone(0)), [SoundCall::Track(1)]);
        assert_eq!(calls(true, -1, Some(1), there(0)), [SoundCall::Track(1)]);
        assert_eq!(calls(true, 1, None, gone(0)), []);
        assert_eq!(calls(true, 1, None, there(0)), [SoundCall::Volume(67)]);
        assert_eq!(calls(true, 1, None, there(67)), []);
    }

    #[test]
    fn an_audio_unit_is_gone_from_the_end_of_its_input_until_a_new_one_reports_its_volume() {
        let (shared, events) = shared();
        let gone = |shared: &Shared| shared.audio_unit_gone.load(Ordering::Acquire);
        assert!(!gone(&shared), "an output that never had one");

        shared.end_reached();
        assert!(gone(&shared));
        while events.try_recv().is_ok() {}

        shared.audio_unit_reported();
        assert!(!gone(&shared));
        assert!(
            shared.audio_dirty.load(Ordering::Acquire),
            "the clock thread looks at the volume again"
        );
        assert!(events.try_recv().is_ok(), "at once");

        shared.error();
        assert!(gone(&shared));
        assert!(shared.failed.load(Ordering::Acquire));
        shared.reset();
        assert!(gone(&shared), "a new media is no new audio unit");
    }

    #[test]
    fn where_a_picture_needs_the_video_output_the_running_time_alone_announces_nothing() {
        let (mut shared, events) = shared();
        shared.needs_video_out = true;

        shared.time_changed(300);
        shared.time_changed(600);
        assert!(
            !shared.started.load(Ordering::Acquire),
            "the input plays, nothing is drawn"
        );
        assert!(events.try_recv().is_err());

        shared.video_out_at(700);
        shared.time_changed(900);

        assert!(shared.started.load(Ordering::Acquire));
    }

    #[test]
    fn an_input_that_stays_without_its_video_output_fails_after_the_limit() {
        let limit = u64::try_from(FIRST_FRAME_LIMIT.as_millis()).expect("fits");
        let (mut needs, _events) = shared();
        needs.needs_video_out = true;
        needs.waits_from(1000);

        assert!(!needs.lacks_video_output(1000 + limit));
        assert!(needs.lacks_video_output(1001 + limit));

        // A resume starts the wait again, and a video output ends it.
        needs.waits_from(20_000);
        assert!(!needs.lacks_video_output(20_000 + limit));
        needs.video_out_at(20_100);
        assert!(!needs.lacks_video_output(60_000));

        let (elsewhere, _events) = shared();
        elsewhere.waits_from(0);
        assert!(
            !elsewhere.lacks_video_output(60_000),
            "only where the picture needs the output"
        );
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
    fn a_held_position_is_announced_only_by_a_time_past_it_not_by_the_seek_echo_or_a_new_window() {
        let (shared, events) = shared();
        shared.length_ms.store(5000, Ordering::Release);
        shared.hold(2101);

        // libVLC's new window, its answer to the seek (the asked time itself) and a reading from before the seek.
        shared.first_frame();
        shared.time_changed(2101);
        shared.time_changed(15);
        assert!(
            !shared.started.load(Ordering::Acquire),
            "nothing so far says the picture is at 2.101 s"
        );
        assert_eq!(shared.hold_target(), Some(2101));
        assert!(
            events.try_recv().is_err(),
            "the clock is not woken for a picture that is not there"
        );

        shared.time_changed(2297);

        assert!(
            shared.started.load(Ordering::Acquire),
            "a time past the position announces the picture"
        );
        assert_eq!(shared.hold_target(), None);
        assert!(events.try_recv().is_ok());
    }

    #[test]
    fn a_held_position_near_the_end_of_a_looping_file_is_reached_by_the_wrap() {
        let (shared, _events) = shared();
        shared.length_ms.store(5000, Ordering::Release);
        shared.hold(4928);
        shared.time_changed_at(4928, 0);
        shared.video_out_at(400);

        // 72 ms were left at the position; libVLC reports about every 250 ms.
        shared.time_changed_at(120, 650);

        assert!(
            shared.started.load(Ordering::Acquire),
            "the input played past the end and wrapped"
        );
        assert_eq!(shared.loop_gen.load(Ordering::Acquire), 1);
    }

    #[test]
    fn the_start_of_the_input_reported_after_a_resume_seek_is_not_a_wrap() {
        // The real renderer after a Heavy resume at 4.404 s of the 5 s tone clip (debug libvlc-loop-and-resume-black): the
        // seek's echo, libVLC's new video output 588 ms later, at once a time of 15 ms (the input's own start), then the
        // time past the position. The 15 ms looked like a wrap and released the held frame before the picture was there.
        let (shared, events) = shared();
        shared.length_ms.store(5000, Ordering::Release);
        shared.hold(4404);
        shared.time_changed_at(4404, 0);
        shared.video_out_at(588);
        while events.try_recv().is_ok() {}

        shared.time_changed_at(15, 590);

        assert!(
            !shared.started.load(Ordering::Acquire),
            "the start of the input is not the picture at 4.404 s"
        );
        assert_eq!(shared.loop_gen.load(Ordering::Acquire), 0, "nor a wrap");
        assert_eq!(shared.hold_target(), Some(4404));
        assert!(events.try_recv().is_err(), "nothing wakes the clock");

        shared.time_changed_at(4600, 840);

        assert!(
            shared.started.load(Ordering::Acquire),
            "the time past the position announces the picture"
        );
        assert_eq!(shared.loop_gen.load(Ordering::Acquire), 0);
        assert_eq!(shared.hold_target(), None);
    }

    #[test]
    fn a_jump_back_before_the_video_output_is_never_the_wrap_of_a_held_position() {
        let (shared, _events) = shared();
        shared.length_ms.store(5000, Ordering::Release);
        shared.hold(2960);
        shared.time_changed_at(2960, 0);

        shared.time_changed_at(16, 5000);

        assert!(!shared.started.load(Ordering::Acquire));
        assert_eq!(shared.loop_gen.load(Ordering::Acquire), 0);
    }

    #[test]
    fn a_held_wrap_counts_from_the_time_the_input_can_have_played_to_the_end() {
        // 72 ms are left at 4.928 s: at the fastest speed (5) that takes 14.4 ms of play from the video output on.
        let held_at = |at_ms: u64| {
            let (shared, _events) = shared();
            shared.length_ms.store(5000, Ordering::Release);
            shared.hold(4928);
            shared.time_changed_at(4928, 0);
            shared.video_out_at(100);
            shared.time_changed_at(15, at_ms);
            shared.loop_gen.load(Ordering::Acquire)
        };

        assert_eq!(held_at(114), 0, "14 ms of play at speed 5 reach 4.998 s");
        assert_eq!(held_at(115), 1, "15 ms reach the end");
        assert_eq!(held_at(101), 0);
    }

    #[test]
    fn a_held_position_that_no_time_ever_passes_is_reached_once_the_input_can_have_played_to_the_end() {
        // What libVLC 3.0.24 reports of a looping GIF of 600 ms: about 310 ms in every pass, never a time near its end.
        let (shared, events) = shared();
        shared.length_ms.store(600, Ordering::Release);
        shared.hold(317);
        shared.time_changed_at(317, 0);
        shared.video_out_at(100);
        while events.try_recv().is_ok() {}

        // 283 ms are left at the position: at the fastest speed (5) 56.6 ms of play.
        shared.time_changed_at(308, 156);
        assert!(
            !shared.started.load(Ordering::Acquire),
            "the input may still be on its way"
        );
        assert_eq!(shared.hold_target(), Some(317));

        shared.time_changed_at(314, 157);
        assert!(shared.started.load(Ordering::Acquire), "the held frame does not stay");
        assert_eq!(shared.hold_target(), None);
        assert_eq!(shared.loop_gen.load(Ordering::Acquire), 0, "that was no wrap");
        assert!(events.try_recv().is_ok());
    }

    #[test]
    fn a_held_position_of_a_file_of_unknown_length_waits_for_a_time_past_it() {
        let (shared, _events) = shared();
        shared.hold(317);
        shared.video_out_at(100);

        shared.time_changed_at(300, 5000);
        assert!(!shared.started.load(Ordering::Acquire), "nothing says where its end is");

        shared.time_changed_at(320, 5250);
        assert!(shared.started.load(Ordering::Acquire));
    }

    #[test]
    fn without_a_held_position_a_jump_back_is_a_wrap_at_once() {
        let (shared, _events) = shared();
        shared.length_ms.store(5000, Ordering::Release);
        shared.time_changed_at(4600, 0);

        shared.time_changed_at(15, 1);

        assert_eq!(shared.loop_gen.load(Ordering::Acquire), 1);
    }

    #[test]
    fn a_held_position_is_reached_by_the_end_of_a_file_that_does_not_loop() {
        let (shared, events) = shared();
        shared.hold(4990);

        shared.end_reached();

        assert!(shared.started.load(Ordering::Acquire), "the last picture is shown");
        assert!(shared.ended.load(Ordering::Acquire));
        assert!(events.try_recv().is_ok());
    }

    #[test]
    fn without_a_held_position_the_first_time_or_window_announces_the_picture() {
        let (shared, _events) = shared();
        shared.time_changed(0);
        assert!(!shared.started.load(Ordering::Acquire), "time 0 is no picture yet");
        shared.time_changed(150);
        assert!(shared.started.load(Ordering::Acquire));

        let (shared, _events) = self::shared();
        shared.hold(3000);
        shared.unhold();
        shared.first_frame();
        assert!(
            shared.started.load(Ordering::Acquire),
            "a start that was given up holds nothing back"
        );
    }

    #[test]
    fn without_the_core_functions_a_loop_change_builds_a_new_media() {
        // The loader found a core library lacking one of the functions (`Vlc::core` is `None`).
        let control = LoopControl::new(false);

        assert!(!control.usable());
        assert_eq!(control.record(None, 0), LoopTry::Off, "no second warning");
    }

    #[test]
    fn a_count_that_does_not_read_back_turns_the_loop_path_off_for_good_with_one_warning() {
        let control = LoopControl::new(true);
        assert!(control.usable());
        assert_eq!(
            control.record(Some(ChildrenWrite { held: 1, refused: 0 }), 0),
            LoopTry::Took
        );
        assert!(control.usable());

        assert_eq!(
            control.record(Some(ChildrenWrite { held: 0, refused: 1 }), 65_535),
            LoopTry::TurnedOff,
            "the input read back another count"
        );
        assert!(!control.usable(), "every later change builds a new media");
        assert_eq!(
            control.record(Some(ChildrenWrite { held: 0, refused: 0 }), 0),
            LoopTry::Off,
            "the warning is logged once"
        );
    }

    #[test]
    fn a_core_that_finds_no_input_with_the_count_turns_the_loop_path_off() {
        let control = LoopControl::new(true);

        assert_eq!(control.record(Some(ChildrenWrite::default()), 0), LoopTry::TurnedOff);
        assert!(!control.usable());
    }

    #[test]
    fn a_rebuilt_inputs_audio_switch_waits_for_its_video_output() {
        let (shared, events) = shared();
        assert!(shared.audio_ready(), "a first start switches the track at once");

        shared.audio_waits.store(true, Ordering::Release);
        assert!(
            !shared.audio_ready(),
            "a rebuilt input keeps the old video output first"
        );
        shared.video_out();
        assert!(shared.audio_ready(), "its video output is taken");
        assert!(events.try_recv().is_ok(), "the video output wakes the clock thread");

        shared.reset();
        shared.audio_waits.store(true, Ordering::Release);
        shared.ended.store(true, Ordering::Release);
        assert!(
            shared.audio_ready(),
            "an input that ended gets no video output any more"
        );
        shared.reset();
        assert!(shared.audio_ready(), "a new media forgets the wait");
    }

    #[test]
    fn a_new_media_forgets_the_old_one_but_keeps_the_loop_count() {
        let (shared, _events) = shared();
        shared.length_ms.store(5000, Ordering::Release);
        shared.time_changed(4900);
        shared.time_changed(100);
        shared.ended.store(true, Ordering::Release);
        shared.hold(1000);

        shared.reset();

        assert!(!shared.started.load(Ordering::Acquire));
        assert!(!shared.ended.load(Ordering::Acquire));
        assert_eq!(shared.hold_target(), None);
        assert_eq!(shared.last_ms.load(Ordering::Acquire), -1);
        assert_eq!(shared.length_ms.load(Ordering::Acquire), 0);
        assert_eq!(shared.loop_gen.load(Ordering::Acquire), 1);
    }
}
