//! The AVFoundation player: an AVQueuePlayer behind an AVPlayerLayer, inside a host layer of the desktop surface's view
//! that clips it. Everything here runs on the main thread, where AVFoundation's bindings keep the player and the item;
//! the one thing other threads read is the item's CoreMedia timebase (D-030).
//!
//! What the player does is read from it on the pump's turns (a timer while it starts and plays, and every wake); the
//! notifications of the view and its window only wake the surface thread. Nothing is observed by key, so no observer
//! can outlive the object it watches.

use std::{
    path::Path,
    ptr::{self, NonNull},
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::Instant,
};

use block2::{Block, RcBlock};
use objc2::{
    MainThreadMarker,
    encode::{Encode, Encoding, RefEncode},
    msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, Bool, NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{NSView, NSViewFrameDidChangeNotification, NSWindowDidChangeBackingPropertiesNotification};
use objc2_av_foundation::{
    AVLayerVideoGravityResize, AVMediaTypeVideo, AVPlayer, AVPlayerActionAtItemEnd, AVPlayerItem,
    AVPlayerItemDidPlayToEndTimeNotification, AVPlayerItemStatus, AVPlayerLayer, AVPlayerLooper, AVPlayerLooperStatus,
    AVPlayerStatus, AVQueuePlayer,
};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_media::{CMTime, CMTimebase, kCMTimeZero};
use objc2_foundation::{NSError, NSNotification, NSNotificationCenter, NSNotificationName, NSString, NSURL};
use objc2_quartz_core::{CALayer, CATransaction};
use sucrose_core::settings::Stretch;
use sucrose_engine::{PauseLevel, engine::EngineError, fit::layer_rect};
use sucrose_ipc::protocol::PlaybackSettings;

use super::{
    Command, END_GRACE, FIRST_FRAME_LIMIT, LoopStep, Playback, Published, QueueItem, TimeSource, cannot_play, near_end,
    presented_size,
};
use crate::engine::Wake;

/// The timescale of a time made from seconds: fine enough for every common frame rate.
const TIMESCALE: i32 = 90_000;

/// The CoreMedia values the player's messages carry. They are declared here because objc2-av-foundation offers its
/// calls with them only together with CoreMedia's "objc2" feature, whose weak features put two crates Sucrose does not
/// use (objc2-core-audio and objc2-core-audio-types) into Cargo.lock.
mod core_media {
    use super::*;

    /// A `CMTime` as a message argument or result, with the type encoding objc2-core-media gives it.
    #[repr(transparent)]
    #[derive(Clone, Copy)]
    struct Time(CMTime);

    // SAFETY: `Time` is `CMTime`, a C struct of a 64 bit value, a 32 bit timescale, 32 bits of flags and a 64 bit epoch,
    // and CoreMedia's methods declare it as an unnamed struct of those four.
    unsafe impl Encode for Time {
        const ENCODING: Encoding = Encoding::Struct("?", &[i64::ENCODING, i32::ENCODING, u32::ENCODING, i64::ENCODING]);
    }

    /// What a `CMTimebaseRef` points at.
    #[repr(C)]
    struct OpaqueTimebase {
        _private: [u8; 0],
    }

    // SAFETY: CoreMedia declares `CMTimebaseRef` as a pointer to the opaque struct `OpaqueCMTimebase`.
    unsafe impl RefEncode for OpaqueTimebase {
        const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("OpaqueCMTimebase", &[]));
    }

    /// The timebase the item plays by, once it has one.
    pub(super) fn timebase_of(item: &AVPlayerItem) -> Option<CFRetained<CMTimebase>> {
        // SAFETY: `timebase` is a read-only property of AVPlayerItem that holds a CMTimebase or nil; the item is used on
        // the main thread only.
        let timebase: *const OpaqueTimebase = unsafe { msg_send![item, timebase] };
        let timebase = NonNull::new(timebase.cast_mut().cast::<CMTimebase>())?;
        // SAFETY: a live CMTimebase that the property does not hand over, so it is retained here.
        Some(unsafe { CFRetained::retain(timebase) })
    }

    /// The length of the item in seconds; not a number while it is unknown.
    pub(super) fn duration_of(item: &AVPlayerItem) -> f64 {
        // SAFETY: `duration` is a read-only property of AVPlayerItem that returns a CMTime.
        let duration: Time = unsafe { msg_send![item, duration] };
        // SAFETY: CMTimeGetSeconds takes any CMTime.
        unsafe { duration.0.seconds() }
    }

    /// Moves the player to `seconds` of its current item, to the frame and not to the nearest key frame; `done` is
    /// called when the move ended or another one took its place.
    pub(super) fn seek(player: &AVPlayer, seconds: f64, done: &Block<dyn Fn(Bool)>) {
        // SAFETY: CMTimeMakeWithSeconds takes any number and `kCMTimeZero` is a constant of CoreMedia.
        let (to, zero) = unsafe { (Time(CMTime::with_seconds(seconds, TIMESCALE)), Time(kCMTimeZero)) };
        // SAFETY: the selector and its types are AVPlayer's; the player is used on the main thread only, and AVFoundation
        // copies the block, which only touches thread safe values.
        unsafe {
            let _: () = msg_send![
                player,
                seekToTime: to,
                toleranceBefore: zero,
                toleranceAfter: zero,
                completionHandler: done
            ];
        }
    }
}

/// The position of an item, from its timebase. CoreMedia lets any thread read a timebase, and `CMTimebase` and so its
/// `CFRetained` are `Send` and `Sync` for that reason.
struct Timebase(CFRetained<CMTimebase>);

impl TimeSource for Timebase {
    fn seconds(&self) -> f64 {
        // SAFETY: a timebase this value keeps alive; CMTimebaseGetTime and CMTimeGetSeconds are thread safe.
        unsafe { self.0.time().seconds() }
    }
}

/// What NSNotificationCenter gives back for a block observer, and takes to remove it.
type Observer = Retained<ProtocolObject<dyn NSObjectProtocol>>;

/// Calls `tell` whenever `sender` posts `name`, on the thread that posts it.
fn observe(
    name: &NSNotificationName,
    sender: Option<&AnyObject>,
    tell: impl Fn(&NSNotification) + Send + Sync + 'static,
) -> Observer {
    let block = RcBlock::new(move |notification: NonNull<NSNotification>| {
        // SAFETY: the center hands the block a live notification for the length of the call.
        autoreleasepool(|_| tell(unsafe { notification.as_ref() }));
    });
    // SAFETY: `sender` is the object that posts `name`, or none for every sender. With no queue the block runs on the
    // posting thread, and `tell` is safe to call on any thread.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(name),
            sender,
            None,
            &block,
        )
    }
}

/// The view behind a surface's native handle.
fn surface_view(handle: u64) -> Option<Retained<NSView>> {
    let view = ptr::with_exposed_provenance_mut::<NSView>(usize::try_from(handle).ok()?);
    // SAFETY: the handle is the one of a live DesktopSurface, the exposed address of the view it owns, and the renderer
    // drops the engine before the surface (null is answered with None). Called on the main thread only.
    unsafe { Retained::retain(view) }
}

fn start_error(reason: impl Into<String>) -> EngineError {
    EngineError::Start { reason: reason.into() }
}

/// What AVFoundation says went wrong.
fn said(error: Option<Retained<NSError>>) -> String {
    error.map_or_else(
        || "AVFoundation gave no reason".to_owned(),
        |error| {
            format!(
                "{} ({} {})",
                error.localizedDescription().to_string().trim_end_matches('.'),
                error.domain(),
                error.code()
            )
        },
    )
}

/// What AVFoundation says at the end of a jump the player waits for: whether it got there. Empty until then.
type Sought = Arc<OnceLock<bool>>;

/// The address of an item, to know it again.
fn address(item: &Retained<AVPlayerItem>) -> usize {
    Retained::as_ptr(item) as usize
}

/// The player of one video in one view. It is not `Send`: it stays on the thread it was made on.
pub(crate) struct Player {
    mtm: MainThreadMarker,
    view: Retained<NSView>,
    /// The view's own layer, which clips the video layer to the view.
    host: Retained<CALayer>,
    layer: Retained<AVPlayerLayer>,
    queue: Retained<AVQueuePlayer>,
    /// The looper of the file, also after it was told to stop: when it goes, it takes its copies out of the queue, the
    /// one that plays or stands at its end among them.
    looper: Option<Retained<AVPlayerLooper>>,
    observers: Vec<Observer>,
    published: Arc<Published>,
    /// Wakes the surface thread for the next look.
    wake: Wake,
    /// The addresses of the items that reached their end, from the notification's thread.
    ended: Arc<Mutex<Vec<usize>>>,
    url: Retained<NSURL>,
    /// The last item the queue was seen to play: a looper plays copies of the item it was given, and between two of them
    /// the queue can be empty.
    item: Option<Retained<AVPlayerItem>>,
    /// Whether the tracks of the file were read.
    tracks_read: bool,
    /// The sides of the picture as it is shown, once the file told them.
    picture: Option<(u32, u32)>,
    stretch: Stretch,
    /// The passes of the file: Loop Mode, its end, the Heavy pause.
    playback: Playback,
    /// The jump the player waits for: to where a file goes on, or back to its start.
    seeking: Option<Sought>,
    /// Since when the item stands at its end without a word about it.
    standing: Option<Instant>,
    /// When the last frame was left standing.
    held: Option<Instant>,
    paused: bool,
    speed: f64,
    volume: u8,
    muted: bool,
    audio_on: bool,
    loaded: Instant,
    /// The frame the video layer was last given.
    placed: Option<CGRect>,
    closed: bool,
}

impl Player {
    /// Puts a video layer into the view `view` (the surface's native handle) and starts playing the file `path` in it.
    ///
    /// Only the process main thread can.
    pub(crate) fn open(
        view: u64,
        path: &Path,
        settings: &PlaybackSettings,
        published: Arc<Published>,
        wake: Wake,
    ) -> Result<Self, EngineError> {
        let Some(mtm) = MainThreadMarker::new() else {
            return Err(start_error(
                "AVFoundation's player runs on the process main thread only",
            ));
        };
        autoreleasepool(|_| {
            let view = surface_view(view).ok_or_else(|| start_error("there is no view to play the video in"))?;
            let path = path
                .to_str()
                .ok_or_else(|| start_error("the video's path is not text"))?;
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            // SAFETY: on the main thread, as for every call on the player and its layer below.
            let (queue, layer) = unsafe {
                // The player waits by itself for an item and for data and then plays on, which AVFoundation promises only
                // while `automaticallyWaitsToMinimizeStalling` keeps its default.
                let queue = AVQueuePlayer::new(mtm);
                let layer = AVPlayerLayer::playerLayerWithPlayer(Some(&queue));
                if let Some(gravity) = AVLayerVideoGravityResize {
                    layer.setVideoGravity(gravity);
                }
                (queue, layer)
            };
            let host = CALayer::new();
            host.setMasksToBounds(true);
            host.addSublayer(&layer);
            // The layer before `wantsLayer`: the view then hosts it.
            view.setLayer(Some(&host));
            view.setWantsLayer(true);
            let mut player = Self {
                mtm,
                view,
                host,
                layer,
                queue,
                looper: None,
                observers: Vec::new(),
                published,
                wake,
                ended: Arc::default(),
                url,
                item: None,
                tracks_read: false,
                picture: None,
                stretch: settings.stretch,
                playback: Playback::new(settings.looping),
                seeking: None,
                standing: None,
                held: None,
                paused: false,
                speed: 1.0,
                volume: settings.volume,
                muted: false,
                audio_on: true,
                loaded: Instant::now(),
                placed: None,
                closed: false,
            };
            player.follow_view();
            player.follow_ends();
            player.apply_sound();
            player.load();
            player.place();
            Ok(player)
        })
    }

    /// Wakes the surface thread when the view gets a new frame (a move of the surface, a Span) or its window a new
    /// backing scale.
    fn follow_view(&mut self) {
        self.view.setPostsFrameChangedNotifications(true);
        // SAFETY: a constant of AppKit that is never written.
        let resized = unsafe { NSViewFrameDidChangeNotification };
        let told = Arc::clone(&self.wake);
        self.observers.push(observe(resized, Some(&self.view), move |_| told()));
        if let Some(window) = self.view.window() {
            // SAFETY: a constant of AppKit that is never written.
            let rescaled = unsafe { NSWindowDidChangeBackingPropertiesNotification };
            let told = Arc::clone(&self.wake);
            self.observers.push(observe(rescaled, Some(&window), move |_| told()));
        }
    }

    /// Keeps the items that reach their end for the next look, and wakes the surface thread for it.
    fn follow_ends(&mut self) {
        // SAFETY: a constant of AVFoundation that is never written.
        let end = unsafe { AVPlayerItemDidPlayToEndTimeNotification };
        let ended = Arc::clone(&self.ended);
        let told = Arc::clone(&self.wake);
        self.observers.push(observe(end, None, move |notification| {
            if let Some(item) = notification.object() {
                ended
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(Retained::as_ptr(&item) as usize);
                told();
            }
        }));
    }

    /// Gives the empty queue the file, through a looper in Loop Mode. The next look starts it once it is ready.
    fn load(&mut self) {
        // SAFETY: on the main thread; the queue holds no item, so the item can go into it. The player stands still
        // meanwhile: a looper puts the rate back that it found.
        unsafe {
            self.queue.setRate(0.0);
            let item = AVPlayerItem::playerItemWithURL(&self.url, self.mtm);
            // The last frame stays when no looper runs. A looper sets the queue to move on by itself, and puts this back
            // when it was told to stop or goes.
            self.queue.setActionAtItemEnd(AVPlayerActionAtItemEnd::Pause);
            if self.playback.looper() {
                // The route of a wrap (06-PROBE.md c_avf_loop, run 51661443686): AVPlayerLooper, not a seek to the start
                // at the item's end. The looper's longest gap over the four hosted images was 363 ms, the seek's 688 ms
                // (141, 168, 236 and 363 ms against 170, 177, 235 and 688 ms). Both are over 100 ms there, on images
                // that decode on the CPU: neither route is gapless. A file that goes on without its looper wraps by the
                // seek (LoopStep::Replay), which keeps the picture.
                self.looper = Some(AVPlayerLooper::playerLooperWithPlayer_templateItem(&self.queue, &item));
            } else {
                self.queue.insertItem_afterItem(&item, None);
            }
        }
        // Shown at once only when it plays from its start; else once it was sought.
        let shown: Option<&AVPlayer> = if self.playback.resuming() {
            None
        } else {
            Some(&self.queue)
        };
        // SAFETY: on the main thread.
        unsafe { self.layer.setPlayer(shown) };
        self.tracks_read = false;
        self.loaded = Instant::now();
    }

    /// Gives the player the rate it should run at now.
    fn apply_rate(&self) {
        // SAFETY: on the main thread.
        unsafe { self.queue.setRate(self.playback.rate(self.paused, self.speed) as f32) };
    }

    /// Volume and mute are the player's own; a follower plays no sound.
    fn apply_sound(&self) {
        // SAFETY: on the main thread.
        unsafe {
            self.queue.setVolume(f32::from(self.volume.min(100)) / 100.0);
            self.queue.setMuted(self.muted || !self.audio_on);
        }
    }

    /// Carries out one command of the engine handle.
    pub(crate) fn apply(&mut self, command: Command) {
        autoreleasepool(|_| match command {
            Command::Pause { paused, level } => {
                self.paused = paused;
                match (paused, level) {
                    (true, PauseLevel::Heavy) => self.release(),
                    (true, PauseLevel::Light) => self.apply_rate(),
                    (false, _) => self.resume(),
                }
            }
            Command::Loop(looping) => {
                // First a wrap the looper just made: it counts, and what is told to stop is the pass after it.
                self.follow_queue();
                if let Some(step) = self.playback.set_loop(looping) {
                    self.carry_out(step);
                }
            }
            Command::Stretch(stretch) => self.stretch = stretch,
            Command::Speed(speed) => {
                self.speed = speed;
                self.apply_rate();
            }
            Command::Seek(position) => self.seek(position),
            Command::Volume(volume) => {
                self.volume = volume;
                self.apply_sound();
            }
            Command::Mute(muted) => {
                self.muted = muted;
                self.apply_sound();
            }
            Command::Audio(on) => {
                self.audio_on = on;
                self.apply_sound();
            }
            Command::Load(path, settings) => self.load_file(&path, &settings),
        });
    }

    /// The Heavy step of a pause (D-044): keeps the position and lets go of the items and with them the decoder. The
    /// surface holds the picture meanwhile. Does nothing when the file is released already.
    fn release(&mut self) {
        let Some(position) = self.playback.release(self.published.clock_seconds()) else {
            return;
        };
        self.remove_items();
        // SAFETY: on the main thread.
        unsafe { self.layer.setPlayer(None) };
        self.published.new_media();
        tracing::info!(position, "heavy pause");
    }

    /// Plays on: after a Heavy pause the file is loaded again and, from the middle, sought before the layer shows it.
    fn resume(&mut self) {
        let Some(position) = self.playback.resume() else {
            self.apply_rate();
            return;
        };
        self.load();
        tracing::info!(position, "heavy resume");
    }

    /// Plays another file in the same player and layer (D-26).
    fn load_file(&mut self, path: &Path, settings: &PlaybackSettings) {
        self.stretch = settings.stretch;
        self.volume = settings.volume;
        self.apply_sound();
        self.remove_items();
        self.playback.new_file(settings.looping);
        self.published.new_media();
        let Some(path) = path.to_str() else {
            self.fail("the video's path is not text");
            return;
        };
        self.url = NSURL::fileURLWithPath(&NSString::from_str(path));
        if !self.playback.released() {
            self.load();
        }
    }

    /// Does what a change of Loop Mode, the end of a pass or a look at the queue asks for.
    fn carry_out(&mut self, step: LoopStep) {
        match step {
            LoopStep::Replay => {
                if self.can_seek() {
                    // The clock stands at the end until the item is back at its start.
                    self.published.set_clock(None);
                    self.seeking = Some(self.jump_to(0.0));
                    self.apply_rate();
                } else {
                    let step = self.playback.restart();
                    self.carry_out(step);
                }
            }
            LoopStep::Restart => {
                self.remove_items();
                self.load();
                self.published.wrapped();
            }
            LoopStep::Reload => {
                self.remove_items();
                self.load();
            }
            LoopStep::DisableLooper => {
                // SAFETY: on the main thread. The looper lets the copy that plays go on to its end, where the queue must
                // stop now.
                let holds_item = unsafe {
                    if let Some(looper) = &self.looper {
                        looper.disableLooping();
                    }
                    self.queue.setActionAtItemEnd(AVPlayerActionAtItemEnd::Pause);
                    self.queue.currentItem().is_some()
                };
                if let Some(step) = self.playback.looper_disabled(holds_item) {
                    self.carry_out(step);
                }
            }
            LoopStep::Hold => self.hold(),
            LoopStep::Wrapped => {
                self.seeking = None;
                // The clock of the item before stands at its end.
                self.published.set_clock(None);
                if self.published.has_started() {
                    self.published.wrapped();
                    tracing::debug!("the video starts over");
                }
            }
            LoopStep::Show => {
                // SAFETY: on the main thread.
                unsafe { self.layer.setPlayer(Some(&self.queue)) };
                self.apply_rate();
            }
            // The next look asks for it.
            LoopStep::SeekAgain => self.seeking = None,
        }
    }

    /// Leaves the last frame standing. A looper that was told to stop puts the queue back as it was before it, and an
    /// item it took away then comes back at its last frame.
    fn hold(&mut self) {
        // SAFETY: on the main thread.
        if unsafe { self.queue.currentItem() }.is_some() {
            tracing::info!("the video ended, its last frame stays");
            self.held = Some(Instant::now());
            self.apply_rate();
            self.published.wake();
        } else {
            tracing::info!("the video ended and left the queue, its last frame is loaded again");
            let step = self.playback.last_frame_lost();
            self.carry_out(step);
        }
    }

    /// Jumps to `position`; a file that is on its way to where it goes on, or back to its start, goes there instead.
    fn seek(&mut self, position: f64) {
        if let Some(step) = self.playback.jump(position) {
            self.carry_out(step);
            return;
        }
        // A jump that cannot be taken now is dropped; a follower that is still off asks again.
        if !position.is_finite() || !self.can_seek() {
            return;
        }
        if self.playback.replaying() {
            self.seeking = Some(self.jump_to(position));
            return;
        }
        let published = Arc::clone(&self.published);
        let done = RcBlock::new(move |_finished: Bool| published.wake());
        core_media::seek(&self.queue, position, &done);
    }

    /// Starts a jump the player waits for; the surface thread is woken at its end. The item has to be ready
    /// ([`Player::can_seek`]).
    fn jump_to(&self, position: f64) -> Sought {
        let sought = Sought::default();
        let answer = Arc::clone(&sought);
        let told = Arc::clone(&self.wake);
        let done = RcBlock::new(move |finished: Bool| {
            // Called once, so the cell is still empty.
            let _ = answer.set(finished.as_bool());
            told();
        });
        core_media::seek(&self.queue, position, &done);
        sought
    }

    /// Whether the player takes a seek that reports its end: AVFoundation raises an exception, which ends the program,
    /// for one sent before the player and its item are ready to play.
    fn can_seek(&self) -> bool {
        // SAFETY: on the main thread.
        unsafe {
            self.queue.status() == AVPlayerStatus::ReadyToPlay
                && self
                    .queue
                    .currentItem()
                    .is_some_and(|item| item.status() == AVPlayerItemStatus::ReadyToPlay)
        }
    }

    /// Takes the jump the player waits for one step on, once the item is ready.
    fn follow_jump(&mut self) {
        let answer = self.seeking.as_ref().and_then(|sought| sought.get().copied());
        if let Some(finished) = answer {
            self.seeking = None;
            if let Some(step) = self.playback.sought(finished) {
                self.carry_out(step);
            }
        }
        let duration = self.published.duration().unwrap_or(0.0);
        if self.seeking.is_none()
            && let Some(position) = self.playback.resume_target(duration, self.published.frame_period().0)
            && self.can_seek()
        {
            self.seeking = Some(self.jump_to(position));
        }
    }

    /// Looks at the queue: whether it moved on to the looper's next copy, and whether an item ended.
    fn follow_queue(&mut self) {
        let ended = std::mem::take(&mut *self.ended.lock().unwrap_or_else(PoisonError::into_inner));
        // SAFETY: on the main thread.
        let current = unsafe { self.queue.currentItem() };
        let (before, now) = (self.item.as_ref().map(address), current.as_ref().map(address));
        let is_over = |item: Option<usize>| item.is_some_and(|item| ended.contains(&item));
        let seen = QueueItem::of(before, now);
        // Kept while the queue is empty: the looper's next copy is another one than this.
        if current.is_some() {
            self.item = current;
        }
        if let Some(step) = self.playback.queue_seen(seen, is_over(before)) {
            self.carry_out(step);
        }
        // A short file can be over again by the time it is first seen.
        if now != before
            && is_over(now)
            && let Some(step) = self.playback.queue_seen(QueueItem::Same, true)
        {
            self.carry_out(step);
        }
    }

    /// Starts the player when it stands and should not, stops it when it runs and should not, and takes an item that
    /// stands at its end for one that ended.
    fn keep_running(&mut self) {
        // SAFETY: on the main thread.
        let rate = f64::from(unsafe { self.queue.rate() });
        let published = &self.published;
        let at_end = near_end(
            published.clock_seconds(),
            published.duration(),
            published.frame_period().0,
        );
        if let Some(wanted) = self.playback.rate_to_set(rate, at_end, self.paused, self.speed) {
            tracing::debug!(rate, wanted, "the player gets its rate");
            // SAFETY: on the main thread.
            unsafe { self.queue.setRate(wanted as f32) };
        }
        if !self.playback.stands_at_end(rate, at_end, self.paused, self.speed) {
            self.standing = None;
        } else if self.standing.get_or_insert_with(Instant::now).elapsed() >= END_GRACE {
            self.standing = None;
            if let Some(step) = self.playback.pass_ended() {
                self.carry_out(step);
            }
        }
    }

    /// Looks at the player: publishes what it told since the last look, puts the video layer in its place and answers
    /// when to look again (`None`: only at the next wake).
    pub(crate) fn tick(&mut self) -> Option<u32> {
        if self.closed {
            return None;
        }
        autoreleasepool(|_| {
            if self.published.failure().is_none() {
                self.look();
            }
            self.place();
        });
        if self.published.failure().is_some() {
            return None;
        }
        let held = self.held.map(|since| since.elapsed());
        self.playback.poll(self.published.has_started(), self.paused, held)
    }

    fn fail(&self, reason: &str) {
        let sentence = cannot_play(reason);
        if self.published.fail(sentence.clone()) {
            tracing::error!(reason = sentence, "the video does not start");
            // SAFETY: on the main thread.
            unsafe { self.queue.setRate(0.0) };
        } else {
            tracing::warn!(reason, "the video player reports an error");
        }
    }

    fn look(&mut self) {
        if self.playback.released() {
            return;
        }
        self.follow_queue();
        // SAFETY: on the main thread.
        let (player_failed, looper_failed) = unsafe {
            (
                (self.queue.status() == AVPlayerStatus::Failed).then(|| said(self.queue.error())),
                self.looper
                    .as_ref()
                    .filter(|looper| looper.status() == AVPlayerLooperStatus::Failed)
                    .map(|looper| said(looper.error())),
            )
        };
        if let Some(reason) = player_failed.or(looper_failed) {
            self.fail(&reason);
            return;
        }
        let ready = self.item.clone().is_some_and(|item| self.read(&item));
        if ready {
            self.follow_jump();
            self.keep_running();
        }
        // SAFETY: on the main thread.
        let shown = ready && !self.playback.resuming() && unsafe { self.layer.isReadyForDisplay() };
        if !self.published.has_started() && shown {
            self.published.first_frame();
            tracing::info!(
                after_ms = self.loaded.elapsed().as_millis() as u64,
                picture = ?self.picture,
                duration_s = self.published.duration(),
                "avfoundation first frame"
            );
        }
        if !self.published.has_started() && self.loaded.elapsed() > FIRST_FRAME_LIMIT {
            self.fail(&format!("no picture came within {} s", FIRST_FRAME_LIMIT.as_secs()));
        }
    }

    /// Takes what the item tells; `true` when it is ready to play.
    fn read(&mut self, item: &AVPlayerItem) -> bool {
        // SAFETY: on the main thread.
        let status = unsafe { item.status() };
        if status == AVPlayerItemStatus::Failed {
            // SAFETY: on the main thread.
            let reason = said(unsafe { item.error() });
            self.fail(&reason);
        }
        if status != AVPlayerItemStatus::ReadyToPlay {
            return false;
        }
        if !self.tracks_read {
            self.tracks_read = true;
            if !self.read_tracks(item) {
                self.fail("it has no video track");
                return false;
            }
            self.published.set_duration(core_media::duration_of(item));
        }
        // SAFETY: on the main thread.
        let shown = unsafe { item.presentationSize() };
        if shown.width >= 0.5 && shown.height >= 0.5 {
            self.picture = Some(presented_size((shown.width, shown.height), [1.0, 0.0, 0.0, 1.0]));
        }
        if !self.published.has_clock()
            && !self.playback.replaying()
            && let Some(timebase) = core_media::timebase_of(item)
        {
            self.published.set_clock(Some(Arc::new(Timebase(timebase))));
        }
        true
    }

    /// The first video track's frame rate and picture; `false` without one. The item is ready, so the tracks are
    /// loaded and reading them does not block.
    fn read_tracks(&mut self, item: &AVPlayerItem) -> bool {
        // SAFETY: a constant of AVFoundation that is never written.
        let Some(video) = (unsafe { AVMediaTypeVideo }) else {
            return false;
        };
        // SAFETY: on the main thread.
        #[allow(deprecated, reason = "the asynchronous form is for an asset that is not loaded yet")]
        let tracks = unsafe { item.asset().tracksWithMediaType(video) };
        let Some(track) = tracks.firstObject() else {
            return false;
        };
        // SAFETY: on the main thread; plain values of a loaded track.
        let (natural, turn, rate) = unsafe {
            (
                track.naturalSize(),
                track.preferredTransform(),
                track.nominalFrameRate(),
            )
        };
        let picture = presented_size((natural.width, natural.height), [turn.a, turn.b, turn.c, turn.d]);
        if picture.0 > 0 && picture.1 > 0 {
            self.picture = Some(picture);
        }
        self.published.set_frame_rate(f64::from(rate));
        true
    }

    /// Gives the video layer the rectangle of the stretch mode: `layer_rect` for the view's size in points and the scale
    /// of its backing. Until the picture's size is known the layer covers the view.
    fn place(&mut self) {
        let size = self.view.bounds().size;
        if size.width <= 0.0 || size.height <= 0.0 {
            return;
        }
        let scale = self.view.convertRectToBacking(self.view.bounds()).size.width / size.width;
        let frame = self.picture.map_or_else(
            || CGRect::new(CGPoint::new(0.0, 0.0), size),
            |picture| {
                let [left, top, right, bottom] =
                    layer_rect(self.stretch, picture, (size.width, size.height), scale).map(f64::from);
                // A layer counts from its bottom; the rectangle is centred, so both ways give the same.
                CGRect::new(
                    CGPoint::new(left, size.height - bottom),
                    CGSize::new(right - left, bottom - top),
                )
            },
        );
        if self.placed == Some(frame) {
            return;
        }
        self.placed = Some(frame);
        CATransaction::begin();
        // The layer jumps to its place: no animation from the one before.
        CATransaction::setDisableActions(true);
        self.layer.setFrame(frame);
        CATransaction::commit();
        tracing::info!(
            stretch = ?self.stretch,
            picture = ?self.picture,
            view_points = ?(size.width, size.height),
            scale,
            layer = ?(frame.origin.x, frame.origin.y, frame.size.width, frame.size.height),
            host = ?(self.host.bounds().size.width, self.host.bounds().size.height),
            "avfoundation fit"
        );
    }

    /// Empties the queue; the looper is told to stop first, so it adds no further copy.
    fn remove_items(&mut self) {
        // SAFETY: on the main thread.
        unsafe {
            if let Some(looper) = self.looper.take()
                && looper.status() != AVPlayerLooperStatus::Cancelled
            {
                looper.disableLooping();
            }
            self.queue.removeAllItems();
        }
        self.item = None;
        self.seeking = None;
        self.standing = None;
        self.held = None;
        // Their addresses may be given to new items.
        self.ended.lock().unwrap_or_else(PoisonError::into_inner).clear();
        self.published.set_clock(None);
    }

    /// Removes the observers, empties the queue and takes the layers out of the view. Safe to call again.
    pub(crate) fn close(&mut self) {
        if std::mem::replace(&mut self.closed, true) {
            return;
        }
        autoreleasepool(|_| {
            for observer in self.observers.drain(..) {
                // SAFETY: the token is the one `addObserverForName:object:queue:usingBlock:` gave.
                unsafe { NSNotificationCenter::defaultCenter().removeObserver((*observer).as_ref()) };
            }
            self.remove_items();
            // SAFETY: on the main thread.
            unsafe { self.layer.setPlayer(None) };
            self.layer.removeFromSuperlayer();
            self.view.setLayer(None);
            self.view.setWantsLayer(false);
        });
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.close();
    }
}
