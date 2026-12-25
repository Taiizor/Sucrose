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
    sync::Arc,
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
    AVLayerVideoGravityResize, AVMediaTypeVideo, AVPlayer, AVPlayerActionAtItemEnd, AVPlayerItem, AVPlayerItemStatus,
    AVPlayerLayer, AVPlayerLooper, AVPlayerLooperStatus, AVPlayerStatus, AVQueuePlayer,
};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_media::{CMTime, CMTimebase, kCMTimeZero};
use objc2_foundation::{NSError, NSNotification, NSNotificationCenter, NSNotificationName, NSString, NSURL};
use objc2_quartz_core::{CALayer, CATransaction};
use sucrose_core::settings::Stretch;
use sucrose_engine::{engine::EngineError, fit::layer_rect};
use sucrose_ipc::protocol::PlaybackSettings;

use super::{Command, FIRST_FRAME_LIMIT, Published, TimeSource, cannot_play, presented_size};
use crate::engine::Wake;

/// The poll while a file starts: how late its first picture can be seen.
const STARTING_MS: u32 = 20;
/// The poll while it plays: how late an item the looper moved on to can be seen.
const PLAYING_MS: u32 = 100;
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

/// The player of one video in one view. It is not `Send`: it stays on the thread it was made on.
pub(crate) struct Player {
    mtm: MainThreadMarker,
    view: Retained<NSView>,
    /// The view's own layer, which clips the video layer to the view.
    host: Retained<CALayer>,
    layer: Retained<AVPlayerLayer>,
    queue: Retained<AVQueuePlayer>,
    looper: Option<Retained<AVPlayerLooper>>,
    observers: Vec<Observer>,
    published: Arc<Published>,
    url: Retained<NSURL>,
    /// The queue's current item as last seen: a looper plays copies of the item it was given.
    item: Option<Retained<AVPlayerItem>>,
    /// Whether the tracks of the file were read.
    tracks_read: bool,
    /// The sides of the picture as it is shown, once the file told them.
    picture: Option<(u32, u32)>,
    stretch: Stretch,
    looping: bool,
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
                let queue = AVQueuePlayer::new(mtm);
                // A local file needs no buffer before it plays, and a lost audio device must not hold the picture.
                queue.setAutomaticallyWaitsToMinimizeStalling(false);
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
                url,
                item: None,
                tracks_read: false,
                picture: None,
                stretch: settings.stretch,
                looping: settings.looping,
                paused: false,
                speed: 1.0,
                volume: settings.volume,
                muted: false,
                audio_on: true,
                loaded: Instant::now(),
                placed: None,
                closed: false,
            };
            player.follow_view(&wake);
            player.apply_sound();
            player.load();
            player.place();
            Ok(player)
        })
    }

    /// Wakes the surface thread when the view gets a new frame (a move of the surface, a Span) or its window a new
    /// backing scale.
    fn follow_view(&mut self, wake: &Wake) {
        self.view.setPostsFrameChangedNotifications(true);
        // SAFETY: a constant of AppKit that is never written.
        let resized = unsafe { NSViewFrameDidChangeNotification };
        let told = Arc::clone(wake);
        self.observers.push(observe(resized, Some(&self.view), move |_| told()));
        if let Some(window) = self.view.window() {
            // SAFETY: a constant of AppKit that is never written.
            let rescaled = unsafe { NSWindowDidChangeBackingPropertiesNotification };
            let told = Arc::clone(wake);
            self.observers.push(observe(rescaled, Some(&window), move |_| told()));
        }
    }

    /// Gives the queue the file, through a looper in Loop Mode, and plays unless paused.
    fn load(&mut self) {
        // SAFETY: on the main thread; the queue holds no item yet, so the item can go into it.
        unsafe {
            let item = AVPlayerItem::playerItemWithURL(&self.url, self.mtm);
            if self.looping {
                // The looper moves the queue from one copy to the next, so the queue must advance at an item's end.
                self.queue.setActionAtItemEnd(AVPlayerActionAtItemEnd::Advance);
                self.looper = Some(AVPlayerLooper::playerLooperWithPlayer_templateItem(&self.queue, &item));
            } else {
                // The last frame stays.
                self.queue.setActionAtItemEnd(AVPlayerActionAtItemEnd::Pause);
                self.queue.insertItem_afterItem(&item, None);
            }
        }
        self.item = None;
        self.tracks_read = false;
        self.loaded = Instant::now();
        self.apply_rate();
    }

    /// The rate the player runs at: the speed asked for, or none while paused.
    fn apply_rate(&self) {
        let rate = if self.paused { 0.0 } else { self.speed };
        // SAFETY: on the main thread.
        unsafe { self.queue.setRate(rate as f32) };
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
            Command::Pause { paused, level: _ } => {
                self.paused = paused;
                self.apply_rate();
            }
            Command::Loop(looping) => self.looping = looping,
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
        });
    }

    fn seek(&self, position: f64) {
        let published = Arc::clone(&self.published);
        let done = RcBlock::new(move |_finished: Bool| published.wake());
        core_media::seek(&self.queue, position, &done);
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
            None
        } else if !self.published.has_started() {
            Some(STARTING_MS)
        } else if self.paused {
            None
        } else {
            Some(PLAYING_MS)
        }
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
        // SAFETY: on the main thread.
        let current = unsafe { self.queue.currentItem() };
        let same = self.item.as_deref().map(ptr::from_ref) == current.as_deref().map(ptr::from_ref);
        if !same {
            self.item = current;
            // The clock of the item before stands at its end.
            self.published.set_clock(None);
        }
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
        // SAFETY: on the main thread.
        if !self.published.has_started() && ready && unsafe { self.layer.isReadyForDisplay() } {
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
            if let Some(looper) = self.looper.take() {
                looper.disableLooping();
            }
            self.queue.removeAllItems();
        }
        self.item = None;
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
