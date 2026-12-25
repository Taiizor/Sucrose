//! What the player and the threads around it share, and the rules that need no Mac: the commands the engine handle
//! queues for the surface thread, the state the player publishes for the clock thread, and the size of a picture after
//! its rotation. The AVFoundation side, which only the main thread runs, is in `player/macos.rs`.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use sucrose_core::settings::Stretch;
use sucrose_engine::{PauseLevel, sync::DEFAULT_FRAME_S};
use sucrose_ipc::protocol::PlaybackSettings;

#[cfg(target_os = "macos")]
pub(crate) mod macos;

/// How long a file may take to its first picture before it counts as one this player cannot play.
pub const FIRST_FRAME_LIMIT: Duration = Duration::from_secs(8);

/// The poll while a file starts, goes back to its start or waits for the queue: how late a change can be seen.
pub const STARTING_MS: u32 = 20;

/// The poll while it plays: how late an item the looper moved on to can be seen.
pub const PLAYING_MS: u32 = 100;

/// How long an item may stand at its end without a word before its pass counts as over.
pub const END_GRACE: Duration = Duration::from_millis(500);

/// How long a file that ended is still looked at. A looper that was told to stop puts the queue back as it was after
/// its last pass, and that can take the item away whose last frame should stay. Wide: nothing tells when it does so, and
/// on an Intel image the desktop was black 4 s after the end, with the item still there half a second before (run
/// 51793481297).
pub const SETTLE: Duration = Duration::from_secs(10);

/// How long the layer may have no picture of the last frame of a file that ended before the file is loaded again for it.
pub const BLANK_GRACE: Duration = Duration::from_millis(300);

/// How soon after a file was loaded once more a second failure ends the tries.
pub const RELOAD_AGAIN: Duration = Duration::from_secs(30);

/// How far the player's rate may be from the one it was given: the difference between an `f32` and an `f64`.
const RATE_TOLERANCE: f64 = 0.001;

/// A command the engine handle queues for the surface thread.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Pauses or plays on, at the level of the pause (D-044).
    Pause {
        /// Whether the wallpaper pauses.
        paused: bool,
        /// How far it is put to rest.
        level: PauseLevel,
    },
    /// Loop Mode.
    Loop(bool),
    /// How the picture is fitted to the view.
    Stretch(Stretch),
    /// The playback speed (the follower's drift correction).
    Speed(f64),
    /// A jump to this position in seconds, exactly.
    Seek(f64),
    /// The volume, 0..=100.
    Volume(u8),
    /// The renderer's mute (a global volume of 0, a follower).
    Mute(bool),
    /// Whether this renderer plays the sound (D-02).
    Audio(bool),
    /// Another verified local file for the same player, with its settings (D-26).
    Load(PathBuf, PlaybackSettings),
}

/// What a change of Loop Mode, the end of a pass or a look at the queue asks the player to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopStep {
    /// Play the file from its start again: the item in the queue is sought back, so its last frame stays until then.
    Replay,
    /// Load the file again and play it from its start, a wrap: there is no item that could be sought back.
    Restart,
    /// Tell the looper to stop: the pass under way is its last.
    DisableLooper,
    /// The pass ended with Loop Mode off: the last frame stays.
    Hold,
    /// The file is at its start again: count the wrap.
    Wrapped,
    /// Load the file again; no wrap.
    Reload,
    /// Load the file again at its last frame in a player of its own, because the layer has no picture of that frame.
    Redraw,
    /// The item stands where the file goes on: show it and play.
    Show,
    /// Ask for the jump to where the file goes on, also when one is under way.
    SeekAgain,
}

/// The queue's current item, compared with the one of the last look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueItem {
    /// The same one, or the first one.
    Same,
    /// Another one: the queue moved on.
    Next,
    /// None any more.
    Gone,
}

impl QueueItem {
    /// Compares the addresses of the item `before` and the current one.
    #[must_use]
    pub fn of(before: Option<usize>, now: Option<usize>) -> Self {
        match (before, now) {
            (Some(_), None) => Self::Gone,
            (Some(before), Some(now)) if before != now => Self::Next,
            _ => Self::Same,
        }
    }
}

/// What the player does with the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// The file is read; the queue is empty.
    Loading,
    /// An item plays, is sought to where the file goes on, or stands at its end.
    Running,
    /// The item reached its end and the looper has not moved the queue on yet.
    AtEnd,
    /// The item is sought back to its start.
    Replaying,
    /// A Heavy pause let the file go.
    Released,
    /// The file failed after its first picture, and again after it was loaded once more.
    GaveUp,
}

/// The passes of a video through the queue, without a player: whether a looper drives the queue, whether the file
/// ended, where a file goes on, and what each command and each look at the queue asks for. Light pauses, the speed and
/// the sound change none of it.
///
/// | State | Loop Mode on | Loop Mode off | The item ends | The queue moves on | The queue is empty |
/// |---|---|---|---|---|---|
/// | Loading | counts at once | counts at once | nothing | nothing | nothing |
/// | A looper plays | - | `DisableLooper`: this is the last pass | waits for the queue | `Wrapped` | waits for the queue |
/// | One item, or a last pass | counts at its end | - | `Replay` in Loop Mode, else `Hold` | `Wrapped`: that pass is the last | as an end when it ended, else `Reload` |
/// | At the end of a copy, its looper told to stop | counts at its end | - | as one item after [`END_GRACE`] | `Wrapped`: that pass is the last | as an end |
/// | Going back to the start | - | counts at the end of the new pass | the end of the pass before: nothing | `Wrapped` | `Restart` |
/// | Ended | `Replay` | - | nothing | `Wrapped`: one more pass | `Hold`: its last frame is loaded again |
/// | Sought to where it goes on | after the end: from the start | `DisableLooper` | nothing | - | `Reload` |
/// | Released | counts at the resume | counts at the resume | nothing | nothing | nothing |
/// | Given up | counts at the next load | counts at the next load | nothing | nothing | nothing |
///
/// An ended file whose last frame is not on the layer is loaded again at that frame, once (`Redraw`).
/// A failure after the first picture loads the file once more where it was, and a second one soon after gives up.
/// A Heavy pause leads from every state to Released and keeps the position; the resume loads the file and seeks. A new
/// file starts every state over, and a released one stays released. A change of Loop Mode during a pass counts from the
/// end of that pass, and a looper is only ever made for a file that is loaded: one that goes on without a looper is
/// sought back at each end, because emptying the queue for a new looper would show a black desktop.
#[derive(Debug, Clone, Copy)]
pub struct Playback {
    stage: Stage,
    looping: bool,
    looper: bool,
    /// The queue was filled by a looper that was told to stop since.
    looper_stopped: bool,
    /// The last pass ended with Loop Mode off.
    ended: bool,
    /// Where the file goes on: sought before the item is shown, and kept by a Heavy pause.
    resume: Option<f64>,
    /// AVFoundation did not take the item there once already.
    refused: bool,
    /// The file was loaded again for the last frame of this end already.
    redrawn: bool,
}

impl Playback {
    /// A file about to be loaded.
    #[must_use]
    pub fn new(looping: bool) -> Self {
        Self {
            stage: Stage::Loading,
            looping,
            looper: looping,
            looper_stopped: false,
            ended: false,
            resume: None,
            refused: false,
            redrawn: false,
        }
    }

    /// Whether a looper drives the queue, or is to be made for the file.
    #[must_use]
    pub fn looper(&self) -> bool {
        self.looper
    }

    /// Whether the last pass ended and the last frame stays.
    #[must_use]
    pub fn ended(&self) -> bool {
        self.ended
    }

    /// Whether a Heavy pause let the file go.
    #[must_use]
    pub fn released(&self) -> bool {
        self.stage == Stage::Released
    }

    /// Whether the file failed for good: nothing of it is asked any more until it is loaded again.
    #[must_use]
    pub fn gave_up(&self) -> bool {
        self.stage == Stage::GaveUp
    }

    /// Whether the item is on its way to where the file goes on, and not shown yet.
    #[must_use]
    pub fn resuming(&self) -> bool {
        self.resume.is_some() && !self.released()
    }

    /// Whether the picture is still awaited: the first one, or the one of a file that was loaded again.
    #[must_use]
    pub fn awaits_picture(&self, started: bool) -> bool {
        !self.released() && !self.gave_up() && (!started || self.loading() || self.resuming())
    }

    /// Whether the item is on its way back to its start.
    #[must_use]
    pub fn replaying(&self) -> bool {
        self.stage == Stage::Replaying
    }

    /// Whether the file is still read, so that the queue is empty.
    #[must_use]
    pub fn loading(&self) -> bool {
        self.stage == Stage::Loading
    }

    /// The file is read again; it then goes into an empty queue, with a looper in Loop Mode.
    fn start_loading(&mut self) {
        self.stage = Stage::Loading;
        self.looper = self.looping;
        self.looper_stopped = false;
        self.refused = false;
    }

    /// Takes that the file was read and is in the queue.
    pub fn loaded(&mut self) {
        if self.loading() {
            self.stage = Stage::Running;
        }
    }

    /// Takes a change of Loop Mode.
    pub fn set_loop(&mut self, looping: bool) -> Option<LoopStep> {
        self.looping = looping;
        if self.released() || self.gave_up() {
            return None;
        }
        if self.loading() {
            self.looper = looping;
        }
        if looping && self.ended {
            self.ended = false;
            if self.resume.is_some() {
                self.resume = Some(0.0);
                self.refused = false;
                return Some(LoopStep::SeekAgain);
            }
            self.stage = Stage::Replaying;
            return Some(LoopStep::Replay);
        }
        if !looping && self.looper && !self.loading() {
            self.looper = false;
            self.looper_stopped = true;
            return Some(LoopStep::DisableLooper);
        }
        None
    }

    /// Takes what the queue holds after the looper was told to stop. A looper still at its set-up put nothing there, so
    /// the file goes into the queue without one.
    pub fn looper_disabled(&mut self, holds_item: bool) -> Option<LoopStep> {
        if holds_item {
            None
        } else if self.stage == Stage::AtEnd {
            self.pass_ended()
        } else {
            self.start_loading();
            Some(LoopStep::Reload)
        }
    }

    /// Takes a look at the queue: its current item against the one before, and whether the one before reached its end.
    pub fn queue_seen(&mut self, item: QueueItem, ended: bool) -> Option<LoopStep> {
        if self.loading() || self.released() || self.gave_up() {
            return None;
        }
        match item {
            // An end that is told while the item goes back to its start is the one of the pass before.
            QueueItem::Same if !ended || self.replaying() || self.resuming() => None,
            QueueItem::Same if self.looper => {
                self.stage = Stage::AtEnd;
                None
            }
            QueueItem::Same => self.pass_ended(),
            // Between two copies.
            QueueItem::Gone if self.looper => {
                if ended && !self.resuming() {
                    self.stage = Stage::AtEnd;
                }
                None
            }
            QueueItem::Next => {
                self.stage = Stage::Running;
                self.ended = false;
                Some(LoopStep::Wrapped)
            }
            QueueItem::Gone if self.ended => Some(LoopStep::Hold),
            QueueItem::Gone if self.replaying() => Some(self.restart()),
            QueueItem::Gone if ended || self.stage == Stage::AtEnd => self.pass_ended(),
            QueueItem::Gone => {
                self.start_loading();
                Some(LoopStep::Reload)
            }
        }
    }

    /// Takes the end of the pass under way. A looper wraps by itself; without one the file goes back to its start in
    /// Loop Mode, else its last frame stays.
    pub fn pass_ended(&mut self) -> Option<LoopStep> {
        let plays = matches!(self.stage, Stage::Running | Stage::AtEnd) && self.resume.is_none();
        if !plays || self.looper || self.ended {
            return None;
        }
        if self.looping {
            self.stage = Stage::Replaying;
            Some(LoopStep::Replay)
        } else {
            self.stage = Stage::Running;
            self.ended = true;
            self.redrawn = false;
            Some(LoopStep::Hold)
        }
    }

    /// The file plays from its start again, but no item can be sought back to it.
    pub fn restart(&mut self) -> LoopStep {
        self.resume = None;
        self.start_loading();
        LoopStep::Restart
    }

    /// The file ended and its item is still in the queue. Whether the item is to be sought to its last frame, which draws
    /// that frame anew: in the queue of a looper that was told to stop near the end of a copy the item can stand at its
    /// end while the layer shows nothing.
    pub fn last_frame_stands(&mut self) -> bool {
        if self.looper_stopped {
            self.resume = Some(f64::MAX);
            self.refused = false;
        }
        self.looper_stopped
    }

    /// The queue let the item go that should stay at its last frame: the file is loaded again and sought there.
    pub fn last_frame_lost(&mut self) -> LoopStep {
        self.resume = Some(f64::MAX);
        self.start_loading();
        LoopStep::Reload
    }

    /// Whether the file ended and the layer should have its last frame now.
    #[must_use]
    pub fn last_frame_due(&self) -> bool {
        self.ended && self.stage == Stage::Running && self.resume.is_none()
    }

    /// Takes for how long the layer has had no picture of the last frame that is due. After [`BLANK_GRACE`] the file is
    /// loaded again at that frame, whatever the cause: the item in the queue can stand there, and be sought there, without
    /// ever being drawn. Once for each end, so a layer that never says it has a picture does not load it over and over.
    pub fn last_frame_missing(&mut self, blank: Duration) -> Option<LoopStep> {
        if !self.last_frame_due() || self.redrawn || blank < BLANK_GRACE {
            return None;
        }
        self.redrawn = true;
        self.last_frame_lost();
        Some(LoopStep::Redraw)
    }

    /// Takes a jump while the file is on its way to where it goes on: it goes on there instead. `None` when the jump is
    /// the player's to make, and for a `position` that is none: AVFoundation raises an exception for it.
    pub fn jump(&mut self, position: f64) -> Option<LoopStep> {
        if !position.is_finite() {
            return None;
        }
        if !self.resuming() {
            if self.stage == Stage::AtEnd {
                self.stage = Stage::Running;
            }
            return None;
        }
        self.resume = Some(position);
        self.refused = false;
        Some(LoopStep::SeekAgain)
    }

    /// Where the item of a file of `duration` seconds is to be sought before it is shown. Its last frame is the last
    /// place there is: the end itself shows nothing.
    #[must_use]
    pub fn resume_target(&self, duration: f64, frame: f64) -> Option<f64> {
        let last_frame = (duration - frame).max(0.0);
        self.resume
            .filter(|_| self.stage == Stage::Running)
            .map(|position| position.clamp(0.0, last_frame))
    }

    /// Takes the end of the jump the player waited for; `finished` is what AVFoundation said about it. A file that does
    /// not get to where it goes on is asked once more, and then shown where it is.
    pub fn sought(&mut self, finished: bool) -> Option<LoopStep> {
        if self.resuming() && !finished && !self.refused {
            self.refused = true;
            Some(LoopStep::SeekAgain)
        } else if self.resuming() {
            self.resume = None;
            self.refused = false;
            Some(LoopStep::Show)
        } else if !self.replaying() {
            None
        } else if finished {
            self.stage = Stage::Running;
            Some(LoopStep::Wrapped)
        } else {
            Some(self.restart())
        }
    }

    /// The rate the player should run at: the speed asked for, or none while paused, after the end and until the item
    /// stands where the file goes on.
    #[must_use]
    pub fn rate(&self, paused: bool, speed: f64) -> f64 {
        let still = matches!(self.stage, Stage::Loading | Stage::Released | Stage::GaveUp);
        if still || paused || self.ended || self.resume.is_some() {
            0.0
        } else {
            speed
        }
    }

    /// The rate to give a player that runs at `rate`, when it is not the one it should run at: AVFoundation stops a
    /// player by itself. The stop at the end of an item without a looper is no such stop.
    #[must_use]
    pub fn rate_to_set(&self, rate: f64, near_end: bool, paused: bool, speed: f64) -> Option<f64> {
        let wanted = self.rate(paused, speed);
        let as_wanted = (rate - wanted).abs() <= RATE_TOLERANCE;
        if as_wanted || self.replaying() || (near_end && !self.looper && wanted > 0.0) {
            return None;
        }
        Some(wanted)
    }

    /// Whether the item stands at its end and nobody said that it ended, or the queue did not move on after its looper
    /// was told to stop. After [`END_GRACE`] that is the end of the pass.
    #[must_use]
    pub fn stands_at_end(&self, rate: f64, near_end: bool, paused: bool, speed: f64) -> bool {
        let stopped = self.stage == Stage::Running && near_end && rate == 0.0 && self.rate(paused, speed) > 0.0;
        !self.looper && (self.stage == Stage::AtEnd || stopped)
    }

    /// The position to keep of a file the player lets go: where it is on its way to, else its `clock`, else its last
    /// frame or its start.
    fn kept(&self, clock: Option<f64>) -> f64 {
        let without_clock = if self.ended { f64::MAX } else { 0.0 };
        self.resume.or(clock).unwrap_or(without_clock)
    }

    /// Takes a failure after the first picture, while the item's clock is at `clock`: the file is loaded once more and
    /// goes on where it was. `since_reload` is how long ago that was done before; a failure within [`RELOAD_AGAIN`] of
    /// it is the last (`None`).
    pub fn failed(&mut self, clock: Option<f64>, since_reload: Option<Duration>) -> Option<LoopStep> {
        if self.released() || self.gave_up() {
            return None;
        }
        if since_reload.is_some_and(|since| since < RELOAD_AGAIN) {
            self.stage = Stage::GaveUp;
            self.resume = None;
            return None;
        }
        self.resume = Some(self.kept(clock)).filter(|position| *position > 0.0);
        self.start_loading();
        Some(LoopStep::Reload)
    }

    /// Takes a Heavy pause while the item's clock is at `clock`: the position the file goes on from, or `None` when it
    /// is released already.
    pub fn release(&mut self, clock: Option<f64>) -> Option<f64> {
        if self.released() {
            return None;
        }
        let position = self.kept(clock);
        self.resume = Some(position);
        self.stage = Stage::Released;
        self.looper = false;
        // The resume loads the file, so its last frame is drawn from the beginning.
        self.redrawn = false;
        Some(position)
    }

    /// Takes the resume of a Heavy pause: the position to load the file again at, or `None` when it was not released.
    pub fn resume(&mut self) -> Option<f64> {
        if !self.released() {
            return None;
        }
        let mut position = self.resume.take().unwrap_or(0.0);
        if self.ended && self.looping {
            self.ended = false;
            position = 0.0;
        }
        self.resume = (position > 0.0).then_some(position);
        self.start_loading();
        Some(position)
    }

    /// Takes another file, with its Loop Mode. A released file stays released and starts at its start.
    pub fn new_file(&mut self, looping: bool) {
        self.looping = looping;
        self.ended = false;
        self.resume = None;
        if !self.released() {
            self.start_loading();
        }
    }

    /// When to look at the player again: soon while it is about to change, now and then while it plays, and not at all
    /// (`None`) while nothing changes by itself. `held` is how long ago the last frame was left standing.
    #[must_use]
    pub fn poll(&self, started: bool, paused: bool, held: Option<Duration>) -> Option<u32> {
        match self.stage {
            Stage::Released | Stage::GaveUp => None,
            Stage::Loading | Stage::Replaying => Some(STARTING_MS),
            _ if !started || self.resume.is_some() => Some(STARTING_MS),
            _ if self.ended => held.is_some_and(|held| held < SETTLE).then_some(PLAYING_MS),
            // A paused queue does not move on; one whose looper was told to stop has an end to wait for.
            Stage::AtEnd if !paused || !self.looper => Some(STARTING_MS),
            _ if paused => None,
            _ => Some(PLAYING_MS),
        }
    }
}

/// The length of a file that can be played, or `None`: a file without one ends as it starts, and AVFoundation raises an
/// exception, which ends the program, when a looper is made for it.
#[must_use]
pub fn playable_length(seconds: f64) -> Option<f64> {
    (seconds.is_finite() && seconds > 0.0).then_some(seconds)
}

/// Whether `position` is within one frame of the end.
#[must_use]
pub fn near_end(position: Option<f64>, duration: Option<f64>, frame: f64) -> bool {
    position
        .zip(duration)
        .is_some_and(|(position, duration)| position >= duration - frame)
}

/// Where the playing video is, readable from any thread.
pub trait TimeSource: Send + Sync {
    /// The position in the file in seconds.
    fn seconds(&self) -> f64;
}

/// What the player on the main thread tells the engine handle: the state of the current file and of playback, and the
/// events the clock thread waits for.
pub struct Published {
    state: Mutex<State>,
    changed: Condvar,
}

impl std::fmt::Debug for Published {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = self.lock();
        f.debug_struct("Published")
            .field("first_frame", &state.first_frame)
            .field("failure", &state.failure)
            .field("duration", &state.duration)
            .field("paused", &state.paused)
            .field("loops", &state.loops)
            .finish_non_exhaustive()
    }
}

struct State {
    first_frame: bool,
    failure: Option<String>,
    duration: Option<f64>,
    /// One frame in seconds, once the file told its frame rate.
    frame: Option<f64>,
    speed: f64,
    paused: bool,
    loops: u32,
    /// Which file or item is current: every new one starts without a first frame.
    generation: u64,
    clock: Option<Arc<dyn TimeSource>>,
    /// How many events the clock cares about happened.
    events: u64,
    /// How many of them [`Published::wait`] reported.
    seen: u64,
}

impl Default for Published {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                first_frame: false,
                failure: None,
                duration: None,
                frame: None,
                speed: 1.0,
                paused: false,
                loops: 0,
                generation: 0,
                clock: None,
                events: 0,
                seen: 0,
            }),
            changed: Condvar::new(),
        }
    }
}

impl Published {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the state and wakes the clock thread.
    fn event(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.lock();
        change(&mut state);
        state.events += 1;
        drop(state);
        self.changed.notify_all();
    }

    /// Records that the first picture of the current file is shown; `true` the first time.
    pub fn first_frame(&self) -> bool {
        let first = !self.lock().first_frame;
        if first {
            self.event(|state| state.first_frame = true);
        }
        first
    }

    /// Records why the file cannot be played. After its first picture there is no start to fail, so nothing is recorded
    /// then; `true` when the reason was taken.
    pub fn fail(&self, reason: String) -> bool {
        {
            let state = self.lock();
            if state.first_frame || state.failure.is_some() {
                return false;
            }
        }
        self.event(|state| state.failure = Some(reason));
        true
    }

    /// Wakes the clock thread for something it looks at itself (a seek that ended).
    pub fn wake(&self) {
        self.event(|_| {});
    }

    /// The length of the current file.
    pub fn set_duration(&self, seconds: f64) {
        self.lock().duration = playable_length(seconds);
    }

    /// The frame rate the file declares; a rate that is none leaves the estimate.
    pub fn set_frame_rate(&self, frames_a_second: f64) {
        let known = frames_a_second.is_finite() && frames_a_second > 0.0;
        self.lock().frame = known.then(|| 1.0 / frames_a_second);
    }

    /// Whether there is something to read the position from.
    #[must_use]
    pub fn has_clock(&self) -> bool {
        self.lock().clock.is_some()
    }

    /// Where the position is read from from now on. A clock where there was none wakes the clock thread: it looked for a
    /// position when the file wrapped, and would otherwise look again only a period later.
    pub fn set_clock(&self, clock: Option<Arc<dyn TimeSource>>) {
        if clock.is_some() && !self.has_clock() {
            self.event(|state| state.clock = clock);
        } else {
            self.lock().clock = clock;
        }
    }

    /// Starts a new file, or the same file again: no picture, no length and no position until the player has them.
    pub fn new_media(&self) {
        self.event(|state| {
            state.first_frame = false;
            state.failure = None;
            state.duration = None;
            state.frame = None;
            state.clock = None;
            state.generation += 1;
        });
    }

    /// The position in seconds, or `None` before the first picture.
    #[must_use]
    pub fn position(&self) -> Option<f64> {
        if !self.lock().first_frame {
            return None;
        }
        self.clock_seconds()
    }

    /// The position the clock gives, also before the first picture and after a Heavy pause let it go: what a Heavy
    /// pause remembers.
    #[must_use]
    pub fn clock_seconds(&self) -> Option<f64> {
        let (clock, duration) = {
            let state = self.lock();
            (state.clock.clone()?, state.duration)
        };
        // Read outside the lock: the clock is the OS's.
        let seconds = clock.seconds();
        if !seconds.is_finite() {
            return None;
        }
        Some(seconds.clamp(0.0, duration.unwrap_or(f64::MAX)))
    }

    /// Takes the first picture away at once, for a Heavy pause: what is shown after the resume counts as the first again,
    /// so the frame the surface holds stays until then (D-044).
    pub fn let_go(&self) {
        self.event(|state| state.first_frame = false);
    }

    /// Counts a wrap from the end of the file to its start, together with the `clock` of the pass that begins (`None` until
    /// its item has one). In one change: the clock thread must not read the end of the pass before with the new count.
    pub fn wrapped(&self, clock: Option<Arc<dyn TimeSource>>) {
        self.event(|state| {
            state.loops = state.loops.saturating_add(1);
            state.clock = clock;
        });
    }

    /// Whether the first picture of the current file is shown.
    #[must_use]
    pub fn has_started(&self) -> bool {
        self.lock().first_frame
    }

    /// Why the current file cannot be played.
    #[must_use]
    pub fn failure(&self) -> Option<String> {
        self.lock().failure.clone()
    }

    /// The length of the current file in seconds.
    #[must_use]
    pub fn duration(&self) -> Option<f64> {
        self.lock().duration
    }

    /// One frame in seconds and whether it is final (the file said it), else 30 frames a second as an estimate.
    #[must_use]
    pub fn frame_period(&self) -> (f64, bool) {
        self.lock()
            .frame
            .map_or((DEFAULT_FRAME_S, false), |seconds| (seconds, true))
    }

    /// The playback speed asked for.
    #[must_use]
    pub fn speed(&self) -> f64 {
        self.lock().speed
    }

    /// Records the playback speed asked for.
    pub fn set_speed(&self, speed: f64) {
        self.lock().speed = speed;
    }

    /// Whether a pause was asked for.
    #[must_use]
    pub fn paused(&self) -> bool {
        self.lock().paused
    }

    /// Records a pause or a resume; a change wakes the clock thread.
    pub fn set_paused(&self, paused: bool) {
        if self.lock().paused != paused {
            self.event(|state| state.paused = paused);
        }
    }

    /// How many times playback wrapped back to the start.
    #[must_use]
    pub fn loops(&self) -> u32 {
        self.lock().loops
    }

    /// How many files, or items of the same file, were started.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.lock().generation
    }

    /// Waits up to `timeout` for an event the clock cares about; `true` when one happened since the last call.
    #[must_use]
    pub fn wait(&self, timeout: Duration) -> bool {
        let mut state = self.lock();
        if state.events == state.seen {
            state = self
                .changed
                .wait_timeout_while(state, timeout, |state| state.events == state.seen)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        let happened = state.events != state.seen;
        state.seen = state.events;
        happened
    }
}

/// The sides of a picture as it is shown: the sides of the track's `natural` size after its preferred `transform` (the
/// `a`, `b`, `c` and `d` of the affine transform), so a quarter turn swaps them. Used until the player item reports its
/// presentation size, which is the size after the rotation already.
#[must_use]
pub fn presented_size(natural: (f64, f64), transform: [f64; 4]) -> (u32, u32) {
    let [a, b, c, d] = transform;
    let (width, height) = natural;
    // A float cast saturates and takes a value that is not a number for 0.
    let side = |length: f64| length.round().max(0.0) as u32;
    (
        side(a.abs() * width + c.abs() * height),
        side(b.abs() * width + d.abs() * height),
    )
}

/// The sentence that ends the start of a video this player cannot play. It names mpv, which plays more.
#[must_use]
pub fn cannot_play(reason: &str) -> String {
    format!(
        "macOS's built-in player can't play this video: {}. Choose mpv in Wallpaper settings.",
        reason.trim_end_matches(['.', ' '])
    )
}

/// The address-free rule of the local file of a video: an absolute path of an existing file (T-06-89).
pub(crate) fn local_path(source: &str) -> Result<&Path, &'static str> {
    if source.is_empty() {
        return Err("the video has no file");
    }
    if source.contains("://") {
        return Err("the built-in video player only plays a local file");
    }
    let path = Path::new(source);
    if !path.is_absolute() {
        return Err("the video's path is not absolute");
    }
    if !path.is_file() {
        return Err("the video's file is missing");
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            atomic::{AtomicU32, Ordering},
            mpsc,
        },
        thread,
        time::Instant,
    };

    use sucrose_engine::fit::layer_rect;

    use super::*;

    struct At(f64);

    impl TimeSource for At {
        fn seconds(&self) -> f64 {
            self.0
        }
    }

    #[test]
    fn the_first_frame_and_a_failure_wake_the_clock_thread() {
        for fails in [false, true] {
            let published = Arc::new(Published::default());
            let waiting = Arc::clone(&published);
            let (done, arrived) = mpsc::channel();
            let thread = thread::spawn(move || {
                let started = Instant::now();
                let happened = waiting.wait(Duration::from_secs(30));
                done.send((happened, started.elapsed())).expect("the test listens");
            });

            if fails {
                assert!(published.fail(cannot_play("it has no video track")));
            } else {
                assert!(published.first_frame());
            }

            let (happened, waited) = arrived
                .recv_timeout(Duration::from_secs(20))
                .expect("the thread came back");
            thread.join().expect("the thread ends");
            assert!(happened && waited < Duration::from_secs(20), "{happened} {waited:?}");
            assert_eq!(published.has_started(), !fails);
            assert_eq!(published.failure().is_some(), fails);
            // The event was reported: nothing is left to wake for.
            assert!(!published.wait(Duration::ZERO));
        }
    }

    #[test]
    fn a_failure_counts_only_before_the_first_frame_and_only_once() {
        let published = Published::default();
        assert!(published.fail("first".to_owned()));
        assert!(!published.fail("second".to_owned()));
        assert_eq!(published.failure().as_deref(), Some("first"));

        published.new_media();
        assert_eq!(published.failure(), None);
        assert!(published.first_frame());
        assert!(!published.first_frame(), "one first frame a file");
        assert!(!published.fail("late".to_owned()));
        assert_eq!(published.failure(), None);
    }

    #[test]
    fn there_is_no_position_before_the_first_frame_and_it_stays_within_the_file() {
        let published = Published::default();
        published.set_clock(Some(Arc::new(At(9.0))));
        assert_eq!(published.position(), None);

        published.first_frame();
        assert_eq!(published.position(), Some(9.0));
        published.set_duration(6.0);
        assert_eq!(published.position(), Some(6.0));
        published.set_clock(Some(Arc::new(At(f64::NAN))));
        assert_eq!(published.position(), None);

        published.new_media();
        assert!(!published.has_started());
        assert_eq!(published.duration(), None);
    }

    #[test]
    fn a_wrap_is_counted_together_with_the_clock_of_its_pass() {
        // Whoever sees the new count reads the new position, never the end of the pass before. Many wraps, because a
        // reader rarely comes between two changes.
        const WRAPS: u32 = 500;
        let published = Arc::new(Published::default());
        published.first_frame();
        let read = Arc::new(AtomicU32::new(0));
        let reader = {
            let (published, read) = (Arc::clone(&published), Arc::clone(&read));
            thread::spawn(move || {
                let mut stale = 0;
                for wrap in 1..=WRAPS {
                    while published.loops() < wrap {
                        thread::yield_now();
                    }
                    stale += u32::from(published.position() != Some(0.1));
                    read.store(wrap, Ordering::SeqCst);
                }
                stale
            })
        };
        for wrap in 1..=WRAPS {
            published.set_clock(Some(Arc::new(At(6.0))));
            published.wrapped(Some(Arc::new(At(0.1))));
            while read.load(Ordering::SeqCst) < wrap {
                thread::yield_now();
            }
        }
        assert_eq!(
            reader.join().expect("the thread ends"),
            0,
            "positions of the pass before"
        );
    }

    #[test]
    fn a_wrap_and_a_clock_that_comes_after_it_wake_the_clock_thread() {
        let published = Published::default();
        published.first_frame();
        published.set_clock(Some(Arc::new(At(6.0))));
        assert!(published.wait(Duration::ZERO));

        // An item that is not ready has no clock yet.
        published.wrapped(None);
        assert!(published.wait(Duration::ZERO));
        assert_eq!((published.loops(), published.position()), (1, None));
        published.set_clock(Some(Arc::new(At(0.2))));
        assert!(published.wait(Duration::ZERO));
        assert_eq!(published.position(), Some(0.2));
        // Another clock in its place, or none, is nothing to wake for.
        published.set_clock(Some(Arc::new(At(0.3))));
        published.set_clock(None);
        assert!(!published.wait(Duration::ZERO));
    }

    #[test]
    fn the_frame_period_is_an_estimate_until_the_file_tells_its_rate() {
        let published = Published::default();
        assert_eq!(published.frame_period(), (DEFAULT_FRAME_S, false));
        published.set_frame_rate(0.0);
        assert_eq!(published.frame_period(), (DEFAULT_FRAME_S, false));
        published.set_frame_rate(25.0);
        assert_eq!(published.frame_period(), (0.04, true));
    }

    #[test]
    fn a_rotated_picture_is_fitted_after_its_rotation() {
        let turned = presented_size((1280.0, 720.0), [0.0, 1.0, -1.0, 0.0]);
        assert_eq!(turned, (720, 1280));
        assert_eq!(presented_size((1280.0, 720.0), [1.0, 0.0, 0.0, 1.0]), (1280, 720));

        let rect = |stretch| layer_rect(stretch, turned, (1920.0, 1080.0), 1.0);
        let close = |got: [f32; 4], want: [f32; 4]| got.iter().zip(want).all(|(got, want)| (got - want).abs() < 0.01);
        for (stretch, want) in [
            (Stretch::None, [600.0, -100.0, 1320.0, 1180.0]),
            (Stretch::Uniform, [656.25, 0.0, 1263.75, 1080.0]),
            (Stretch::UniformToFill, [0.0, -1_166.666_7, 1_920.0, 2_246.666_7]),
            (Stretch::Fill, [0.0, 0.0, 1920.0, 1080.0]),
        ] {
            let got = rect(stretch);
            assert!(close(got, want), "{stretch:?}: {got:?}, not {want:?}");
        }
    }

    /// A file that was read and is in the queue.
    fn playing(looping: bool) -> Playback {
        let mut playback = Playback::new(looping);
        playback.loaded();
        playback
    }

    /// The item of a pass without a looper ended.
    fn ends(playback: &mut Playback) -> Option<LoopStep> {
        playback.queue_seen(QueueItem::Same, true)
    }

    /// A file of one pass that ended with Loop Mode off.
    fn ended() -> Playback {
        let mut playback = playing(false);
        assert_eq!(ends(&mut playback), Some(LoopStep::Hold));
        playback
    }

    /// A looping file whose copy ended before the queue moved on.
    fn between_copies() -> Playback {
        let mut playback = playing(true);
        assert_eq!(ends(&mut playback), None, "a looper wraps by itself");
        playback
    }

    #[test]
    fn a_loop_change_during_a_pass_counts_from_its_end() {
        let mut playback = playing(true);
        assert_eq!(playback.set_loop(false), Some(LoopStep::DisableLooper));
        assert_eq!(playback.looper_disabled(true), None);
        // On again while the pass runs: the pass goes on, and the item goes back to its start when it ends.
        assert_eq!(playback.set_loop(true), None);
        assert_eq!(ends(&mut playback), Some(LoopStep::Replay));
        // No new looper: it would need an empty queue, and with it a black desktop.
        assert!(!playback.looper());
        assert_eq!(playback.sought(true), Some(LoopStep::Wrapped));
        // Later passes go back the same way.
        assert_eq!(ends(&mut playback), Some(LoopStep::Replay));
        assert_eq!(playback.sought(true), Some(LoopStep::Wrapped));

        let mut playback = playing(false);
        assert_eq!(playback.set_loop(true), None);
        assert_eq!(playback.set_loop(false), None);
        assert_eq!(playback.pass_ended(), Some(LoopStep::Hold));
    }

    #[test]
    fn a_loop_turned_on_after_the_end_plays_again() {
        let mut playback = ended();
        assert_eq!(ends(&mut playback), None, "the end is reported once");

        assert_eq!(playback.set_loop(true), Some(LoopStep::Replay));
        assert_eq!(playback.set_loop(true), None);
        assert_eq!(playback.sought(true), Some(LoopStep::Wrapped));
        assert_eq!(playback.set_loop(false), None, "no looper runs");
        assert_eq!(ends(&mut playback), Some(LoopStep::Hold));
    }

    #[test]
    fn an_end_told_again_while_the_item_goes_back_is_no_second_end() {
        let mut playback = ended();
        assert_eq!(playback.set_loop(true), Some(LoopStep::Replay));
        assert_eq!(ends(&mut playback), None);
        assert_eq!(playback.sought(true), Some(LoopStep::Wrapped));
        // The item would not go back: the file is loaded again, with a looper.
        assert_eq!(ends(&mut playback), Some(LoopStep::Replay));
        assert_eq!(playback.sought(false), Some(LoopStep::Restart));
        assert!(playback.looper() && !playback.replaying());
    }

    #[test]
    fn a_file_that_is_still_read_has_no_looper_to_stop_and_no_end() {
        let mut playback = Playback::new(true);
        assert!(playback.loading());
        assert_eq!(playback.rate(false, 1.0), 0.0);
        assert_eq!(playback.poll(true, true, None), Some(STARTING_MS));
        assert_eq!(playback.queue_seen(QueueItem::Gone, true), None);
        assert_eq!(playback.pass_ended(), None);
        // The change counts for the file that is read: nothing has to be loaded again.
        assert_eq!(playback.set_loop(false), None);
        assert!(!playback.looper());
        playback.loaded();
        assert_eq!(playback.rate(false, 1.0), 1.0);
        assert_eq!(ends(&mut playback), Some(LoopStep::Hold));

        // One that was released meanwhile is not put into the queue.
        let mut playback = Playback::new(true);
        playback.release(None);
        playback.loaded();
        assert!(playback.released());
    }

    #[test]
    fn a_file_without_a_length_is_not_played() {
        for seconds in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(playable_length(seconds), None, "{seconds}");
        }
        assert_eq!(playable_length(0.04), Some(0.04));
    }

    #[test]
    fn a_looper_that_moves_the_queue_on_is_a_wrap() {
        let mut playback = between_copies();
        // For a moment the queue can be empty.
        assert_eq!(playback.queue_seen(QueueItem::Gone, false), None);
        assert_eq!(playback.queue_seen(QueueItem::Next, false), Some(LoopStep::Wrapped));
        assert_eq!(playback.queue_seen(QueueItem::Same, false), None);
        // A wrap nobody saw the end of counts as well.
        assert_eq!(playback.queue_seen(QueueItem::Next, true), Some(LoopStep::Wrapped));
        assert_eq!(playback.poll(true, false, None), Some(PLAYING_MS));
    }

    #[test]
    fn loop_mode_turned_off_before_the_looper_filled_the_queue_loads_the_file_without_one() {
        let mut playback = playing(true);
        assert_eq!(playback.set_loop(false), Some(LoopStep::DisableLooper));
        assert_eq!(playback.looper_disabled(false), Some(LoopStep::Reload));
        assert!(playback.loading() && !playback.looper());
        playback.loaded();
        assert_eq!(ends(&mut playback), Some(LoopStep::Hold));
    }

    #[test]
    fn loop_mode_turned_off_between_two_copies_still_ends() {
        // The queue stays at the end of the copy: after the grace that is the end of the pass.
        let mut playback = between_copies();
        assert_eq!(playback.set_loop(false), Some(LoopStep::DisableLooper));
        assert_eq!(playback.looper_disabled(true), None);
        assert!(playback.stands_at_end(1.0, true, false, 1.0));
        assert_eq!(playback.pass_ended(), Some(LoopStep::Hold));

        // The queue is empty: the end was told already.
        let mut playback = between_copies();
        assert_eq!(playback.set_loop(false), Some(LoopStep::DisableLooper));
        assert_eq!(playback.looper_disabled(false), Some(LoopStep::Hold));

        // The queue moved on all the same: that pass is the last.
        let mut playback = between_copies();
        assert_eq!(playback.set_loop(false), Some(LoopStep::DisableLooper));
        assert_eq!(playback.looper_disabled(true), None);
        assert_eq!(playback.queue_seen(QueueItem::Next, false), Some(LoopStep::Wrapped));
        assert!(!playback.stands_at_end(1.0, false, false, 1.0));
        assert_eq!(ends(&mut playback), Some(LoopStep::Hold));
    }

    #[test]
    fn an_item_the_queue_let_go_at_its_end_comes_back_at_its_last_frame() {
        // Together with the end, and after it.
        let mut together = playing(false);
        assert_eq!(together.queue_seen(QueueItem::Gone, true), Some(LoopStep::Hold));
        let mut later = ended();
        assert_eq!(later.queue_seen(QueueItem::Gone, false), Some(LoopStep::Hold));
        assert_eq!(
            later.poll(true, false, Some(Duration::ZERO)),
            Some(PLAYING_MS),
            "seen soon"
        );
        for playback in [&mut together, &mut later] {
            assert_eq!(playback.last_frame_lost(), LoopStep::Reload);
            assert_eq!(playback.resume_target(6.0, 0.5), None, "no item yet");
            playback.loaded();
            assert_eq!(playback.resume_target(6.0, 0.5), Some(5.5));
            assert_eq!(playback.sought(true), Some(LoopStep::Show));
            assert!(playback.ended() && playback.rate(false, 1.0) == 0.0);
            assert_eq!(
                playback.set_loop(true),
                Some(LoopStep::Replay),
                "Loop Mode on plays it again"
            );
        }

        // In Loop Mode the next pass begins instead.
        let mut playback = playing(false);
        playback.set_loop(true);
        assert_eq!(playback.queue_seen(QueueItem::Gone, true), Some(LoopStep::Replay));
        assert_eq!(playback.queue_seen(QueueItem::Gone, false), Some(LoopStep::Restart));
        // An item that goes before its end is given again.
        let mut playback = playing(false);
        assert_eq!(playback.queue_seen(QueueItem::Gone, false), Some(LoopStep::Reload));
    }

    #[test]
    fn the_last_frame_in_the_queue_of_a_stopped_looper_is_drawn_anew() {
        let mut playback = playing(true);
        assert_eq!(playback.set_loop(false), Some(LoopStep::DisableLooper));
        assert_eq!(playback.looper_disabled(true), None);
        assert_eq!(ends(&mut playback), Some(LoopStep::Hold));
        assert!(playback.last_frame_stands());
        assert_eq!(playback.poll(true, false, Some(Duration::ZERO)), Some(STARTING_MS));
        assert_eq!(playback.resume_target(6.0, 0.5), Some(5.5));
        assert_eq!(playback.rate(false, 1.0), 0.0, "it stays ended");
        assert_eq!(ends(&mut playback), None, "the end is reported once");
        assert_eq!(playback.sought(true), Some(LoopStep::Show));
        assert!(playback.ended() && !playback.resuming() && playback.rate(false, 1.0) == 0.0);
        // The looper takes the item away after all.
        assert_eq!(playback.queue_seen(QueueItem::Gone, false), Some(LoopStep::Hold));
        assert_eq!(playback.last_frame_lost(), LoopStep::Reload);
        playback.loaded();
        assert_eq!(playback.sought(true), Some(LoopStep::Show));
        assert!(!playback.last_frame_stands(), "no looper filled this queue");

        // Loop Mode turned on while the frame is drawn anew: the file goes on from its start.
        let mut playback = playing(true);
        playback.set_loop(false);
        ends(&mut playback);
        playback.last_frame_stands();
        assert_eq!(playback.set_loop(true), Some(LoopStep::SeekAgain));
        assert_eq!(playback.resume_target(6.0, 0.5), Some(0.0));
        assert_eq!(playback.sought(true), Some(LoopStep::Show));
        assert_eq!(playback.rate(false, 1.0), 1.0);

        // A file that never had a looper keeps the frame it has.
        let mut playback = ended();
        assert!(!playback.last_frame_stands() && !playback.resuming());
    }

    #[test]
    fn a_last_frame_the_layer_does_not_have_loads_the_file_again_once_for_each_end() {
        // The queue of a stopped looper: the item is sought to its last frame, and the layer still has nothing.
        let mut playback = playing(true);
        playback.set_loop(false);
        assert_eq!(playback.last_frame_missing(BLANK_GRACE), None, "the file still plays");
        assert_eq!(ends(&mut playback), Some(LoopStep::Hold));
        playback.last_frame_stands();
        assert!(!playback.last_frame_due(), "it is on its way there");
        assert_eq!(playback.last_frame_missing(BLANK_GRACE), None);
        assert_eq!(playback.sought(true), Some(LoopStep::Show));
        assert!(playback.last_frame_due());
        assert_eq!(
            playback.last_frame_missing(BLANK_GRACE - Duration::from_millis(1)),
            None
        );
        assert_eq!(playback.last_frame_missing(BLANK_GRACE), Some(LoopStep::Redraw));

        // The file is loaded without a looper, sought to its last frame and shown there; it stays ended.
        assert!(playback.loading() && !playback.looper() && playback.ended());
        playback.loaded();
        assert_eq!(playback.resume_target(6.0, 0.5), Some(5.5));
        assert_eq!(playback.sought(true), Some(LoopStep::Show));
        assert_eq!(playback.rate(false, 1.0), 0.0);
        assert!(playback.last_frame_due());
        assert_eq!(playback.last_frame_missing(SETTLE), None, "once");

        // The next end counts anew, and so does the resume of a Heavy pause.
        assert_eq!(playback.set_loop(true), Some(LoopStep::Replay));
        assert!(!playback.last_frame_due());
        assert_eq!(playback.sought(true), Some(LoopStep::Wrapped));
        playback.set_loop(false);
        assert_eq!(ends(&mut playback), Some(LoopStep::Hold));
        assert_eq!(playback.last_frame_missing(BLANK_GRACE), Some(LoopStep::Redraw));
        playback.release(None);
        assert_eq!(playback.last_frame_missing(BLANK_GRACE), None, "there is no item");
        playback.resume();
        playback.loaded();
        assert_eq!(playback.sought(true), Some(LoopStep::Show));
        assert_eq!(playback.last_frame_missing(BLANK_GRACE), Some(LoopStep::Redraw));
    }

    #[test]
    fn a_player_that_stopped_by_itself_gets_its_rate_again() {
        let looping = playing(true);
        assert_eq!(looping.rate_to_set(0.0, false, false, 1.05), Some(1.05));
        assert_eq!(looping.rate_to_set(f64::from(1.05_f32), false, false, 1.05), None);
        // One that should stand still does not run on.
        assert_eq!(looping.rate_to_set(1.0, false, true, 1.0), Some(0.0));
        assert_eq!(looping.rate_to_set(0.0, false, true, 1.0), None);
        assert_eq!(ended().rate_to_set(1.0, true, false, 1.0), Some(0.0));

        // Within a frame of the end the queue stops an item without a looper, and a looper does not.
        assert_eq!(looping.rate_to_set(0.0, true, false, 1.0), Some(1.0));
        let single = playing(false);
        assert_eq!(single.rate_to_set(0.0, true, false, 1.0), None);
        assert_eq!(single.rate_to_set(0.0, false, false, 1.0), Some(1.0));
    }

    #[test]
    fn an_item_that_stands_at_its_end_without_a_word_has_ended() {
        let single = playing(false);
        assert!(single.stands_at_end(0.0, true, false, 1.0));
        assert!(!single.stands_at_end(1.0, true, false, 1.0), "it still plays");
        assert!(
            !single.stands_at_end(0.0, false, false, 1.0),
            "it stopped before its end"
        );
        assert!(!single.stands_at_end(0.0, true, true, 1.0), "it is paused");
        assert!(!ended().stands_at_end(0.0, true, false, 1.0));
        assert!(
            !between_copies().stands_at_end(0.0, true, false, 1.0),
            "its looper moves on"
        );

        assert!(near_end(Some(5.97), Some(6.0), 0.04) && near_end(Some(6.0), Some(6.0), 0.04));
        assert!(!near_end(Some(5.9), Some(6.0), 0.04));
        assert!(!near_end(None, Some(6.0), 0.04) && !near_end(Some(5.0), None, 0.04));
    }

    #[test]
    fn a_jump_back_from_the_end_of_a_copy_is_no_end() {
        let mut playback = between_copies();
        assert_eq!(playback.jump(1.0), None, "the player makes it");
        assert_eq!(playback.set_loop(false), Some(LoopStep::DisableLooper));
        assert_eq!(playback.looper_disabled(true), None);
        assert!(!playback.stands_at_end(1.0, false, false, 1.0));
    }

    #[test]
    fn a_second_heavy_pause_changes_nothing() {
        let mut playback = playing(true);
        assert_eq!(playback.release(Some(2.5)), Some(2.5));
        assert_eq!(playback.release(Some(0.0)), None);
        // Nothing plays while the file is released.
        assert_eq!(playback.pass_ended(), None);
        assert_eq!(playback.queue_seen(QueueItem::Gone, true), None);
        assert_eq!(playback.jump(1.0), None);
        assert_eq!(playback.resume_target(6.0, 0.04), None);
        assert_eq!(playback.resume(), Some(2.5));
        assert!(playback.looper());
        assert_eq!(playback.resume(), None, "one reload for two pauses");
        // Paused again on the way: the same position, not the clock's.
        assert_eq!(playback.release(Some(0.1)), Some(2.5));
    }

    #[test]
    fn a_file_goes_on_only_once_it_was_sought() {
        let mut playback = playing(true);
        playback.release(Some(2.5));
        playback.resume();
        playback.loaded();
        assert!(playback.resuming());
        assert_eq!(playback.rate(false, 1.0), 0.0);
        assert_eq!(playback.resume_target(6.0, 0.04), Some(2.5));
        // A jump asked for meanwhile takes its place.
        assert_eq!(playback.jump(4.0), Some(LoopStep::SeekAgain));
        assert_eq!(playback.resume_target(6.0, 0.04), Some(4.0));
        assert_eq!(playback.sought(true), Some(LoopStep::Show));
        assert_eq!(playback.resume_target(6.0, 0.04), None);
        assert_eq!(playback.rate(false, 1.0), 1.0);
        assert_eq!(playback.sought(true), None, "no jump is waited for");
    }

    #[test]
    fn a_file_that_does_not_get_to_where_it_goes_on_is_asked_twice() {
        let mut playback = playing(true);
        playback.release(Some(2.5));
        playback.resume();
        playback.loaded();
        assert_eq!(playback.sought(false), Some(LoopStep::SeekAgain));
        assert_eq!(playback.resume_target(6.0, 0.04), Some(2.5), "the same position");
        assert_eq!(playback.sought(false), Some(LoopStep::Show), "shown where it is");
        assert!(!playback.resuming() && playback.rate(false, 1.0) == 1.0);

        // Another position is asked twice again.
        playback.release(Some(2.5));
        playback.resume();
        playback.loaded();
        assert_eq!(playback.sought(false), Some(LoopStep::SeekAgain));
        assert_eq!(playback.jump(4.0), Some(LoopStep::SeekAgain));
        assert_eq!(playback.sought(false), Some(LoopStep::SeekAgain));
        assert_eq!(playback.sought(true), Some(LoopStep::Show));
    }

    #[test]
    fn a_file_goes_on_at_a_place_it_has() {
        // Released at its very end, which no item can be sought to.
        let mut playback = ended();
        assert_eq!(playback.release(Some(6.0)), Some(6.0));
        playback.resume();
        playback.loaded();
        assert_eq!(playback.resume_target(6.0, 0.04), Some(5.96));
        assert_eq!(playback.resume_target(0.02, 0.04), Some(0.0), "a file of one frame");
        // A position that is none leaves the one before.
        for position in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(playback.jump(position), None);
            assert_eq!(playback.resume_target(6.0, 0.04), Some(5.96));
        }
        assert_eq!(playback.jump(-1.0), Some(LoopStep::SeekAgain));
        assert_eq!(playback.resume_target(6.0, 0.04), Some(0.0));
    }

    #[test]
    fn a_failure_after_the_first_picture_loads_the_file_once_more_and_then_ends() {
        let mut playback = playing(true);
        assert_eq!(playback.failed(Some(2.5), None), Some(LoopStep::Reload));
        assert!(playback.loading() && playback.looper() && playback.awaits_picture(true));
        playback.loaded();
        assert_eq!(playback.resume_target(6.0, 0.04), Some(2.5), "it goes on where it was");
        assert_eq!(playback.sought(true), Some(LoopStep::Show));
        assert!(!playback.awaits_picture(true) && playback.awaits_picture(false));

        // A failure long after the reload is a new one.
        assert_eq!(playback.failed(Some(3.0), Some(RELOAD_AGAIN)), Some(LoopStep::Reload));
        // Soon after it, and before the file got to where it goes on: that was the last try.
        assert_eq!(playback.failed(None, Some(Duration::from_secs(1))), None);
        assert!(playback.gave_up() && !playback.awaits_picture(true));
        assert_eq!(playback.poll(true, false, None), None, "nothing is looked at any more");
        assert_eq!(playback.rate(false, 1.0), 0.0);
        assert_eq!(playback.failed(None, None), None);
        assert_eq!(playback.queue_seen(QueueItem::Gone, true), None);
        assert_eq!(playback.set_loop(false), None);

        // A Heavy pause and its resume, or another file, try it again.
        let mut paused = playback;
        assert!(paused.release(None).is_some());
        assert!(paused.resume().is_some() && paused.loading() && !paused.looper());
        playback.new_file(true);
        assert!(playback.loading() && playback.looper());
    }

    #[test]
    fn a_failure_keeps_the_last_frame_and_the_way_to_a_position() {
        let mut playback = ended();
        assert_eq!(playback.failed(None, None), Some(LoopStep::Reload));
        playback.loaded();
        assert_eq!(playback.resume_target(6.0, 0.04), Some(5.96));
        assert!(playback.ended());

        let mut playback = playing(true);
        playback.release(Some(2.5));
        assert_eq!(playback.failed(None, None), None, "nothing plays that could fail");
        playback.resume();
        assert_eq!(playback.failed(Some(0.0), None), Some(LoopStep::Reload));
        playback.loaded();
        assert_eq!(playback.resume_target(6.0, 0.04), Some(2.5));
    }

    #[test]
    fn loop_mode_changed_while_released_counts_at_the_resume() {
        let mut playback = playing(true);
        playback.release(Some(1.0));
        assert_eq!(playback.set_loop(false), None);
        assert_eq!(playback.resume(), Some(1.0));
        assert!(!playback.looper());

        // Released after the end, with Loop Mode turned on meanwhile: the file plays from the start.
        let mut playback = ended();
        playback.release(Some(6.0));
        assert_eq!(playback.set_loop(true), None);
        assert_eq!(playback.resume(), Some(0.0));
        assert!(playback.looper() && !playback.resuming());

        // The same while the file is on its way to its last frame.
        let mut playback = ended();
        playback.release(None);
        playback.resume();
        assert_eq!(playback.set_loop(true), Some(LoopStep::SeekAgain));
        assert!(playback.looper());
        playback.loaded();
        assert_eq!(playback.resume_target(6.0, 0.04), Some(0.0));
        assert_eq!(playback.sought(true), Some(LoopStep::Show));
        assert_eq!(playback.rate(false, 1.0), 1.0);
    }

    #[test]
    fn a_new_file_starts_over_also_while_released() {
        let mut playback = ended();
        playback.new_file(true);
        assert!(playback.looper() && !playback.ended());
        assert_eq!(playback.pass_ended(), None);

        playback.release(Some(3.0));
        playback.new_file(false);
        assert_eq!(playback.resume(), Some(0.0), "the new file starts at its start");
        playback.loaded();
        assert_eq!(playback.pass_ended(), Some(LoopStep::Hold));
    }

    #[test]
    fn the_player_is_looked_at_only_while_something_can_change() {
        let looping = playing(true);
        assert_eq!(
            looping.poll(false, true, None),
            Some(STARTING_MS),
            "its first picture comes"
        );
        assert_eq!(looping.poll(true, false, None), Some(PLAYING_MS));
        assert_eq!(looping.poll(true, true, None), None);
        assert_eq!(between_copies().poll(true, false, None), Some(STARTING_MS));
        assert_eq!(between_copies().poll(true, true, None), None, "a paused queue stays");

        let mut ended = ended();
        assert_eq!(ended.poll(true, false, Some(SETTLE)), None);
        assert_eq!(ended.poll(true, false, None), None);
        ended.set_loop(true);
        assert_eq!(
            ended.poll(true, true, None),
            Some(STARTING_MS),
            "it goes back to its start"
        );
        ended.release(None);
        assert_eq!(ended.poll(true, false, None), None);
    }

    #[test]
    fn the_sentence_names_mpv_and_keeps_one_full_stop() {
        assert_eq!(
            cannot_play("The operation could not be completed."),
            "macOS's built-in player can't play this video: The operation could not be completed. \
             Choose mpv in Wallpaper settings."
        );
    }

    #[test]
    fn only_a_local_absolute_file_reaches_avfoundation() {
        for source in ["", "https://example.com/a.mp4", "file:///tmp/a.mp4", "relative/a.mp4"] {
            assert!(local_path(source).is_err(), "{source}");
        }
        let file = std::env::current_exe().expect("the test executable has a path");
        assert_eq!(local_path(&file.to_string_lossy()), Ok(file.as_path()));
    }
}
