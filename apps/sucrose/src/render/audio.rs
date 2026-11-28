//! The renderer's audio level controller (PROP-05, D-06, Phase 2 D-02, D-04): the volume of the audio sessions of this
//! renderer's own process tree (the renderer and the web engine processes it started), which is how the Sucrose set of a
//! URL wallpaper or a Web theme without its own file is applied and how a follower of a Duplicate group stays silent
//! whatever page it shows.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use sucrose_engine_web::pages::{SucroseLevels, apply_sucrose_change};
use sucrose_platform::{Platform, PlatformError};

/// The level the sessions of this renderer should have, 0.0 to 1.0, or `None` to leave them alone.
///
/// `global` is the wallpaper volume of the settings (0 to 100), `set` the values of the Sucrose set when the theme has one,
/// `follower` whether another renderer of the group plays the sound. A follower is silent whatever the set says; a renderer
/// without a set that plays the sound keeps the behaviour of its engine (the global volume of a page is PLAY-02, Round D);
/// full volume without mute is the state the sessions start in, so nothing is set (and no timer runs) for it.
#[must_use]
pub fn audio_level(global: u8, set: Option<SucroseLevels>, follower: bool) -> Option<f32> {
    if follower {
        return Some(0.0);
    }
    let set = set?;
    let volume = if set.volume.is_nan() {
        0.0
    } else {
        set.volume.clamp(0.0, 100.0)
    };
    if set.muted {
        return Some(0.0);
    }
    let global = global.min(100);
    if volume >= 100.0 && global >= 100 {
        return None;
    }
    Some((f64::from(global) / 100.0 * volume / 100.0) as f32)
}

/// How often the sessions are set again while a level is wanted: a page can open a new audio session at any time, and
/// Chromium sets the volume of a stream it creates itself.
pub const REAPPLY: Duration = Duration::from_secs(2);

/// What the controller knows and the level follows from.
#[derive(Debug, Clone, Copy)]
struct Wanted {
    /// The wallpaper volume of the settings, 0 to 100.
    global: u8,
    /// The values of the Sucrose set, for a theme that has one.
    set: Option<SucroseLevels>,
    /// Whether another renderer of the group plays the sound.
    follower: bool,
}

/// What the worker thread is told.
enum Message {
    /// The level the sessions should have now; `None` gives them back their full volume and stops the re-applying.
    Level(Option<f32>),
    /// The renderer ends: give the sessions their full volume back and leave.
    Stop,
}

struct Worker {
    sender: mpsc::Sender<Message>,
    handle: thread::JoinHandle<()>,
}

/// Sets the volume of the audio sessions of this renderer's process tree to the level its set, its role and the wallpaper
/// volume ask for (D-06, D-02). The sessions are changed by one worker thread that exists only while a level is wanted: a
/// renderer at full volume that plays the sound has no thread and no timer (low resource use).
pub struct AudioController {
    platform: Arc<dyn Platform>,
    /// The process whose tree is changed: this renderer, never a value that came over IPC (T-04-112).
    root: u32,
    period: Duration,
    wanted: Mutex<Wanted>,
    worker: Mutex<Option<Worker>>,
    /// Set by the worker when the OS cannot set a session volume: nothing is tried again.
    unsupported: Arc<AtomicBool>,
    stopped: AtomicBool,
}

impl AudioController {
    /// A controller for the process `root`. `set` is the Sucrose set's values for a theme that has one, `global` the
    /// wallpaper volume. A level that needs setting starts the worker at once.
    #[must_use]
    pub fn new(
        platform: Arc<dyn Platform>,
        root: u32,
        period: Duration,
        global: u8,
        set: Option<SucroseLevels>,
    ) -> Self {
        let controller = Self {
            platform,
            root,
            period,
            wanted: Mutex::new(Wanted {
                global,
                set,
                follower: false,
            }),
            worker: Mutex::new(None),
            unsupported: Arc::new(AtomicBool::new(false)),
            stopped: AtomicBool::new(false),
        };
        controller.update();
        controller
    }

    /// Whether this renderer has a Sucrose set (its property changes are the controller's, not the page's).
    #[must_use]
    pub fn has_set(&self) -> bool {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner).set.is_some()
    }

    /// The wallpaper volume changed.
    pub fn set_global(&self, global: u8) {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner).global = global;
        self.update();
    }

    /// The role of this renderer in its group changed: a follower plays no sound.
    pub fn set_follower(&self, follower: bool) {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner).follower = follower;
        self.update();
    }

    /// A property change of the editor (`ToRenderer::ApplyProperty`). Returns whether it was one of the Sucrose set.
    pub fn apply_change(&self, key: &str, control_json: &str) -> bool {
        let taken = {
            let mut wanted = self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
            match wanted.set.as_mut() {
                Some(levels) => apply_sucrose_change(levels, key, control_json),
                None => false,
            }
        };
        if taken {
            self.update();
        }
        taken
    }

    /// Gives the sessions their full volume back and ends the worker. The renderer calls it before its engine is dropped,
    /// while the sessions still exist; later changes do nothing.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        let worker = self.worker.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(worker) = worker {
            let _ = worker.sender.send(Message::Stop);
            if worker.handle.join().is_err() {
                tracing::warn!("the audio level thread panicked");
            }
        }
    }

    /// Works out the level again and hands it to the worker, starting the worker when a level is wanted.
    fn update(&self) {
        if self.stopped.load(Ordering::SeqCst) || self.unsupported.load(Ordering::SeqCst) {
            return;
        }
        let wanted = *self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
        let level = audio_level(wanted.global, wanted.set, wanted.follower);
        let mut worker = self.worker.lock().unwrap_or_else(PoisonError::into_inner);
        if worker.is_none() {
            if level.is_none() {
                return;
            }
            let (sender, receiver) = mpsc::channel();
            let platform = Arc::clone(&self.platform);
            let unsupported = Arc::clone(&self.unsupported);
            let (root, period) = (self.root, self.period);
            match thread::Builder::new()
                .name("audio-level".to_owned())
                .spawn(move || work(platform.as_ref(), root, period, &receiver, &unsupported))
            {
                Ok(handle) => *worker = Some(Worker { sender, handle }),
                Err(error) => {
                    tracing::warn!(%error, "cannot start the audio level thread, the sessions keep their volume");
                    return;
                }
            }
        }
        if let Some(worker) = worker.as_ref() {
            let _ = worker.sender.send(Message::Level(level));
        }
    }
}

/// One call of the platform and what is logged about it; `false` when the OS cannot set a session volume at all.
fn apply_level(
    platform: &dyn Platform,
    root: u32,
    unsupported: &AtomicBool,
    logged: &mut Option<(usize, i32)>,
    level: f32,
    restoring: bool,
) -> bool {
    match platform.set_process_tree_volume(root, level, level <= 0.0) {
        Ok(sessions) => {
            let key = (sessions, (level * 100.0).round() as i32);
            if sessions > 0 && *logged != Some(key) {
                *logged = Some(key);
                if restoring {
                    tracing::info!(sessions, "audio level restored");
                } else {
                    tracing::info!(sessions, level = %format!("{level:.2}"), "audio level applied");
                }
            } else if sessions == 0 {
                tracing::debug!(level = %format!("{level:.2}"), "no audio session to set yet");
            }
            true
        }
        Err(PlatformError::Unsupported(what)) => {
            tracing::info!(
                what,
                "the per-wallpaper volume of web pages is not available on this OS"
            );
            unsupported.store(true, Ordering::SeqCst);
            false
        }
        Err(error) => {
            tracing::debug!(%error, "the audio sessions could not be set, trying again");
            true
        }
    }
}

/// The worker: applies the level it is told, again every `period` while one is wanted, and gives the full volume back when
/// none is wanted any more or the renderer ends.
fn work(
    platform: &dyn Platform,
    root: u32,
    period: Duration,
    receiver: &mpsc::Receiver<Message>,
    unsupported: &AtomicBool,
) {
    let mut wanted: Option<f32> = None;
    // Whether the sessions of this renderer hold a level this worker set.
    let mut changed = false;
    // The last (session count, level in hundredths) that was logged, so a steady level logs once.
    let mut logged: Option<(usize, i32)> = None;
    let apply = |logged: &mut Option<(usize, i32)>, level: f32, restoring: bool| {
        apply_level(platform, root, unsupported, logged, level, restoring)
    };
    loop {
        let message = if wanted.is_some() {
            match receiver.recv_timeout(period) {
                Ok(message) => Some(message),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => Some(Message::Stop),
            }
        } else {
            Some(receiver.recv().unwrap_or(Message::Stop))
        };
        match message {
            Some(Message::Level(level)) => {
                wanted = level;
                match level {
                    Some(level) => {
                        changed = true;
                        if !apply(&mut logged, level, false) {
                            return;
                        }
                    }
                    None if changed => {
                        changed = false;
                        logged = None;
                        let _ = apply(&mut logged, 1.0, true);
                    }
                    None => {}
                }
            }
            Some(Message::Stop) => {
                if changed {
                    let _ = apply(&mut logged, 1.0, true);
                }
                return;
            }
            None => {
                if let Some(level) = wanted
                    && !apply(&mut logged, level, false)
                {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(volume: f64, muted: bool) -> Option<SucroseLevels> {
        Some(SucroseLevels { volume, muted })
    }

    #[test]
    fn the_level_is_the_wallpaper_volume_times_the_sets_volume() {
        assert_eq!(audio_level(100, levels(50.0, false), false), Some(0.5));
        assert_eq!(audio_level(50, levels(50.0, false), false), Some(0.25));
        assert_eq!(audio_level(40, levels(100.0, false), false), Some(0.4));
        assert_eq!(audio_level(100, levels(0.0, false), false), Some(0.0));
    }

    #[test]
    fn mute_is_silence_whatever_the_volumes_are() {
        assert_eq!(audio_level(100, levels(100.0, true), false), Some(0.0));
        assert_eq!(audio_level(80, levels(30.0, true), false), Some(0.0));
    }

    #[test]
    fn a_follower_is_silent_with_or_without_a_set() {
        assert_eq!(audio_level(100, None, true), Some(0.0));
        assert_eq!(audio_level(100, levels(100.0, false), true), Some(0.0));
        assert_eq!(audio_level(0, levels(50.0, false), true), Some(0.0));
    }

    #[test]
    fn full_volume_without_mute_and_a_master_or_lone_renderer_is_left_alone() {
        assert_eq!(audio_level(100, levels(100.0, false), false), None);
        assert_eq!(audio_level(100, Some(SucroseLevels::default()), false), None);
    }

    #[test]
    fn a_renderer_without_a_set_that_plays_the_sound_keeps_its_engines_behaviour() {
        for global in [0, 40, 100] {
            assert_eq!(audio_level(global, None, false), None, "global {global}");
        }
    }

    #[test]
    fn a_volume_outside_the_range_is_held_to_it_and_a_global_above_100_counts_as_100() {
        assert_eq!(audio_level(100, levels(250.0, false), false), None);
        assert_eq!(audio_level(100, levels(-5.0, false), false), Some(0.0));
        assert_eq!(audio_level(200, levels(50.0, false), false), Some(0.5));
        assert_eq!(
            audio_level(100, levels(f64::NAN, false), false),
            Some(0.0),
            "not a number is silence"
        );
    }

    /// A platform that records the calls it gets.
    struct Recorder {
        calls: Mutex<Vec<(u32, f32, bool)>>,
        sessions: usize,
        unsupported: bool,
    }

    impl Recorder {
        fn new(sessions: usize, unsupported: bool) -> Arc<Self> {
            Arc::new(Self {
                calls: Mutex::new(Vec::new()),
                sessions,
                unsupported,
            })
        }

        fn calls(&self) -> Vec<(u32, f32, bool)> {
            self.calls.lock().unwrap_or_else(PoisonError::into_inner).clone()
        }
    }

    impl Platform for Recorder {
        fn name(&self) -> &'static str {
            "recorder"
        }

        fn capabilities(&self) -> sucrose_platform::Capabilities {
            sucrose_platform::Capabilities::default()
        }

        fn set_process_tree_volume(&self, root_pid: u32, level: f32, muted: bool) -> Result<usize, PlatformError> {
            self.calls
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((root_pid, level, muted));
            if self.unsupported {
                Err(PlatformError::Unsupported("per-process audio session volume"))
            } else {
                Ok(self.sessions)
            }
        }
    }

    const PERIOD: Duration = Duration::from_millis(20);

    fn controller(recorder: &Arc<Recorder>, global: u8, set: Option<SucroseLevels>) -> AudioController {
        AudioController::new(Arc::clone(recorder) as Arc<dyn Platform>, 4242, PERIOD, global, set)
    }

    /// Waits up to two seconds for `done` to hold of the recorded calls.
    fn wait_for(recorder: &Recorder, done: impl Fn(&[(u32, f32, bool)]) -> bool) -> Vec<(u32, f32, bool)> {
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            let calls = recorder.calls();
            if done(&calls) || std::time::Instant::now() > deadline {
                return calls;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn settle() {
        thread::sleep(PERIOD * 6);
    }

    #[test]
    fn a_renderer_at_full_volume_that_plays_the_sound_has_no_thread_and_makes_no_call() {
        let recorder = Recorder::new(1, false);
        let audio = controller(&recorder, 100, levels(100.0, false));
        audio.set_global(100);
        settle();

        assert!(recorder.calls().is_empty());
        assert!(
            audio.worker.lock().unwrap_or_else(PoisonError::into_inner).is_none(),
            "no worker, no timer"
        );
        let without_set = controller(&recorder, 40, None);
        settle();
        assert!(
            recorder.calls().is_empty(),
            "a page without a set keeps the behaviour of its engine"
        );
        assert!(
            without_set
                .worker
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_none()
        );
    }

    #[test]
    fn the_set_volume_reaches_the_sessions_of_this_process_and_is_set_again_for_a_session_that_opens_later() {
        let recorder = Recorder::new(2, false);
        let audio = controller(&recorder, 100, Some(SucroseLevels::default()));
        assert!(audio.apply_change("volume", r#"{"type":"slider","value":50}"#));

        let calls = wait_for(&recorder, |calls| calls.len() >= 4);

        assert!(calls.len() >= 4, "set at once and again every period: {calls:?}");
        assert!(calls.iter().all(|call| *call == (4242, 0.5, false)), "{calls:?}");
        audio.stop();
    }

    #[test]
    fn mute_silences_and_unmuting_gives_the_set_volume_back() {
        let recorder = Recorder::new(1, false);
        let audio = controller(&recorder, 100, levels(80.0, false));
        assert!(audio.apply_change("muted", r#"{"type":"checkbox","value":true}"#));
        wait_for(&recorder, |calls| calls.contains(&(4242, 0.0, true)));

        assert!(audio.apply_change("muted", r#"{"type":"checkbox","value":false}"#));
        let calls = wait_for(&recorder, |calls| calls.last() == Some(&(4242, 0.8, false)));

        assert_eq!(calls.last(), Some(&(4242, 0.8, false)), "{calls:?}");
        audio.stop();
    }

    #[test]
    fn going_back_to_full_volume_restores_the_sessions_once_and_the_timer_stops() {
        let recorder = Recorder::new(1, false);
        let audio = controller(&recorder, 100, levels(30.0, false));
        wait_for(&recorder, |calls| !calls.is_empty());

        assert!(audio.apply_change("volume", r#"{"type":"slider","value":100}"#));
        let calls = wait_for(&recorder, |calls| calls.last() == Some(&(4242, 1.0, false)));
        assert_eq!(calls.last(), Some(&(4242, 1.0, false)), "{calls:?}");
        settle();

        let after = recorder.calls().len();
        settle();
        assert_eq!(
            recorder.calls().len(),
            after,
            "no call once the sessions are back at full volume"
        );
        audio.stop();
    }

    #[test]
    fn a_follower_is_muted_whatever_page_it_shows_and_a_promotion_gives_the_sound_back() {
        let recorder = Recorder::new(1, false);
        let audio = controller(&recorder, 100, None);
        audio.set_follower(true);

        let calls = wait_for(&recorder, |calls| !calls.is_empty());
        assert_eq!(calls.first(), Some(&(4242, 0.0, true)));

        audio.set_follower(false);
        let calls = wait_for(&recorder, |calls| calls.last() == Some(&(4242, 1.0, false)));
        assert_eq!(calls.last(), Some(&(4242, 1.0, false)), "{calls:?}");
        audio.stop();
    }

    #[test]
    fn a_page_that_opens_no_session_gets_calls_and_no_error() {
        let recorder = Recorder::new(0, false);
        let audio = controller(&recorder, 100, levels(50.0, false));

        let calls = wait_for(&recorder, |calls| calls.len() >= 3);

        assert!(calls.len() >= 3, "the controller keeps trying: {calls:?}");
        audio.stop();
    }

    #[test]
    fn where_the_os_cannot_set_session_volumes_one_call_is_made_and_nothing_is_tried_again() {
        let recorder = Recorder::new(0, true);
        let audio = controller(&recorder, 100, levels(50.0, false));
        wait_for(&recorder, |calls| !calls.is_empty());
        settle();

        audio.set_global(30);
        audio.set_follower(true);
        settle();

        assert_eq!(recorder.calls().len(), 1, "{:?}", recorder.calls());
    }

    #[test]
    fn stopping_restores_the_sessions_once_and_later_changes_do_nothing() {
        let recorder = Recorder::new(1, false);
        let audio = controller(&recorder, 100, levels(50.0, false));
        wait_for(&recorder, |calls| !calls.is_empty());

        audio.stop();
        let calls = recorder.calls();
        assert_eq!(calls.last(), Some(&(4242, 1.0, false)), "{calls:?}");
        audio.set_global(10);
        audio.apply_change("muted", r#"{"type":"checkbox","value":true}"#);
        settle();

        assert_eq!(recorder.calls(), calls);
    }

    #[test]
    fn a_change_that_is_not_of_the_set_is_not_taken() {
        let recorder = Recorder::new(1, false);
        let with_set = controller(&recorder, 100, Some(SucroseLevels::default()));
        let without_set = controller(&recorder, 100, None);

        assert!(!with_set.apply_change("brightness", r#"{"type":"slider","value":20}"#));
        assert!(!without_set.apply_change("volume", r#"{"type":"slider","value":20}"#));
        assert!(with_set.has_set() && !without_set.has_set());
        settle();
        assert!(recorder.calls().is_empty());
    }
}
