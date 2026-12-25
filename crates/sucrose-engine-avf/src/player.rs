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

/// What a change of Loop Mode or the end of a pass asks the player to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopStep {
    /// Give the queue the file through a new looper, from its start.
    MakeLooper,
    /// Tell the looper to stop: the pass under way is its last.
    DisableLooper,
    /// The pass ended with Loop Mode off: the last frame stays.
    Hold,
}

/// The rules of Loop Mode and of a Heavy pause, without a player: whether a looper drives the queue, whether the file
/// ended, and where a released file goes on. A change of Loop Mode during a pass counts from the end of that pass, and
/// a looper is only ever made at the start of one (the rule of the web video's loop: turned on after the end, the file
/// plays from the start).
#[derive(Debug, Clone, Copy)]
pub struct Playback {
    looping: bool,
    looper: bool,
    /// The last pass ended with Loop Mode off.
    ended: bool,
    /// Where a Heavy pause let the file go.
    released: Option<f64>,
}

impl Playback {
    /// A file about to be loaded.
    #[must_use]
    pub fn new(looping: bool) -> Self {
        Self {
            looping,
            looper: looping,
            ended: false,
            released: None,
        }
    }

    /// Whether a looper drives the queue.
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
        self.released.is_some()
    }

    /// Takes a change of Loop Mode.
    pub fn set_loop(&mut self, looping: bool) -> Option<LoopStep> {
        self.looping = looping;
        if self.released.is_some() {
            return None;
        }
        if looping && self.ended {
            self.ended = false;
            self.looper = true;
            return Some(LoopStep::MakeLooper);
        }
        if !looping && self.looper {
            self.looper = false;
            return Some(LoopStep::DisableLooper);
        }
        None
    }

    /// Takes the end of the pass under way. A looper wraps by itself; without one the file starts over in Loop Mode, else
    /// its last frame stays.
    pub fn pass_ended(&mut self) -> Option<LoopStep> {
        if self.released.is_some() || self.looper || self.ended {
            return None;
        }
        if self.looping {
            self.looper = true;
            Some(LoopStep::MakeLooper)
        } else {
            self.ended = true;
            Some(LoopStep::Hold)
        }
    }

    /// Takes a Heavy pause at `position`; `false` when the file is released already.
    pub fn release(&mut self, position: f64) -> bool {
        if self.released.is_some() {
            return false;
        }
        self.released = Some(position);
        self.looper = false;
        true
    }

    /// Takes the resume of a Heavy pause: the position to load the file again at, or `None` when it was not released.
    pub fn resume(&mut self) -> Option<f64> {
        let position = self.released.take()?;
        self.looper = self.looping;
        if self.ended && self.looping {
            self.ended = false;
            return Some(0.0);
        }
        Some(position)
    }

    /// Takes another file, with its Loop Mode. A released file stays released and starts at its start.
    pub fn new_file(&mut self, looping: bool) {
        self.looping = looping;
        self.ended = false;
        if self.released.is_some() {
            self.released = Some(0.0);
        } else {
            self.looper = looping;
        }
    }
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
        self.lock().duration = (seconds.is_finite() && seconds > 0.0).then_some(seconds);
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

    /// Where the position is read from from now on.
    pub fn set_clock(&self, clock: Option<Arc<dyn TimeSource>>) {
        self.lock().clock = clock;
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

    /// Counts a wrap from the end of the file to its start.
    pub fn wrapped(&self) {
        self.event(|state| state.loops = state.loops.saturating_add(1));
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
    use std::{sync::mpsc, thread, time::Instant};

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

    #[test]
    fn a_loop_change_during_a_pass_counts_from_its_end() {
        let mut playback = Playback::new(true);
        assert_eq!(playback.set_loop(false), Some(LoopStep::DisableLooper));
        // On again while the pass runs: the pass goes on, and the looper is made when it ends.
        assert_eq!(playback.set_loop(true), None);
        assert!(!playback.looper());
        assert_eq!(playback.pass_ended(), Some(LoopStep::MakeLooper));
        assert!(playback.looper());
        // The looper wraps by itself from here on.
        assert_eq!(playback.pass_ended(), None);

        let mut playback = Playback::new(false);
        assert_eq!(playback.set_loop(true), None);
        assert_eq!(playback.set_loop(false), None);
        assert_eq!(playback.pass_ended(), Some(LoopStep::Hold));
    }

    #[test]
    fn a_loop_turned_on_after_the_end_plays_again() {
        let mut playback = Playback::new(false);
        assert_eq!(playback.pass_ended(), Some(LoopStep::Hold));
        assert_eq!(playback.pass_ended(), None, "the end is reported once");

        assert_eq!(playback.set_loop(true), Some(LoopStep::MakeLooper));
        assert_eq!(playback.set_loop(true), None);
        assert_eq!(playback.set_loop(false), Some(LoopStep::DisableLooper));
        assert_eq!(playback.pass_ended(), Some(LoopStep::Hold));
    }

    #[test]
    fn a_second_heavy_pause_changes_nothing() {
        let mut playback = Playback::new(true);
        assert!(playback.release(2.5));
        assert!(!playback.release(0.0));
        // Nothing plays while the file is released.
        assert_eq!(playback.pass_ended(), None);
        assert_eq!(playback.resume(), Some(2.5));
        assert!(playback.looper());
        assert_eq!(playback.resume(), None, "one reload for two pauses");
    }

    #[test]
    fn loop_mode_changed_while_released_counts_at_the_resume() {
        let mut playback = Playback::new(true);
        assert!(playback.release(1.0));
        assert_eq!(playback.set_loop(false), None);
        assert_eq!(playback.resume(), Some(1.0));
        assert!(!playback.looper());

        // Released after the end, with Loop Mode turned on meanwhile: the file plays from the start.
        let mut playback = Playback::new(false);
        assert_eq!(playback.pass_ended(), Some(LoopStep::Hold));
        assert!(playback.release(6.0));
        assert_eq!(playback.set_loop(true), None);
        assert_eq!(playback.resume(), Some(0.0));
        assert!(playback.looper());
    }

    #[test]
    fn a_new_file_starts_over_also_while_released() {
        let mut playback = Playback::new(false);
        assert_eq!(playback.pass_ended(), Some(LoopStep::Hold));
        playback.new_file(true);
        assert!(playback.looper());
        assert_eq!(playback.pass_ended(), None);

        assert!(playback.release(3.0));
        playback.new_file(false);
        assert_eq!(playback.resume(), Some(0.0), "the new file starts at its start");
        assert_eq!(playback.pass_ended(), Some(LoopStep::Hold));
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
