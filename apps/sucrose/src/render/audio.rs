//! The renderer's audio controller (PROP-05, PLAY-02, D-06, D-045, Phase 2 D-02, D-04): the volume of the audio sessions of
//! this renderer's own process tree (the renderer and the web engine processes it started), which is how the global wallpaper
//! volume reaches the page of a Web theme or a URL and how the Sucrose set of a theme without its own file is applied, and
//! the per-page mute of the web engine, which is how a follower of a Duplicate group, a muted set and a volume of 0 stay
//! silent whatever page is shown. A session is never muted (Windows keeps a session's mute per executable and a killed
//! renderer would leave it behind, D-045); a mute lives in the page, which ends with the renderer.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use sucrose_engine::Engine;
use sucrose_engine_web::pages::{SucroseLevels, apply_sucrose_change};
use sucrose_platform::{Platform, PlatformError};

/// What the controller asks of the audio sessions and of the page for one state of the settings, the set and the role.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioState {
    /// The level the sessions of this renderer should have, above 0.0 and below 1.0, or `None` to leave them alone (they
    /// start at full volume): at full volume, while the page is muted, and for a page that applies the volume itself.
    pub session: Option<f32>,
    /// Whether the page is muted with the web engine's own per-page mute (D-045).
    pub muted: bool,
}

/// The volume of the Sucrose set, 0.0 to 100.0; a set without one counts as full volume, not a number as silence.
fn set_volume_of(set: Option<SucroseLevels>) -> f64 {
    match set {
        None => 100.0,
        Some(set) if set.volume.is_nan() => 0.0,
        Some(set) => set.volume.clamp(0.0, 100.0),
    }
}

/// What the audio of this renderer is to be, as the page's mute and the sessions' level.
///
/// `global` is the wallpaper volume of the settings (0 to 100), `set` the values of the Sucrose set when the theme has one,
/// `follower` whether another renderer of the group plays the sound, `page_applies` whether the page applies the volume
/// itself (a generated Gif, Video or YouTube page does, so the sessions are not touched twice). The page is muted for a
/// follower, a global volume of 0, a muted set and a set volume of 0; a muted page gets no session level. Otherwise the
/// sessions get the global volume times the set's volume while that is below full volume; full volume is the state the
/// sessions start in, so nothing is set (and no timer runs) for it.
#[must_use]
pub fn audio_state(global: u8, set: Option<SucroseLevels>, follower: bool, page_applies: bool) -> AudioState {
    let global = global.min(100);
    let volume = set_volume_of(set);
    let muted = follower || global == 0 || set.is_some_and(|set| set.muted) || volume <= 0.0;
    let level = f64::from(global) / 100.0 * volume / 100.0;
    let session = (!muted && !page_applies && level < 1.0).then_some(level as f32);
    AudioState { session, muted }
}

/// The volume the engine is told (0 to 100), which a theme page reads as `VolumeLevel`: what the user hears, 0 while the
/// page is silenced. A page that applies the volume itself is told the global volume, as before: it is silenced by its own
/// audio flag.
fn engine_volume(global: u8, set: Option<SucroseLevels>, state: AudioState, page_applies: bool) -> u8 {
    let global = global.min(100);
    if page_applies {
        return global;
    }
    if state.muted {
        return 0;
    }
    (f64::from(global) * set_volume_of(set) / 100.0)
        .round()
        .clamp(0.0, 100.0) as u8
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

/// What was last handed to the engine, so an equal state changes nothing.
#[derive(Debug, Clone, Copy)]
struct Applied {
    /// The page mute the engine was last told.
    muted: bool,
    /// The volume the engine was last told, 0 to 100.
    volume: u8,
}

/// Mutes the page with the engine's own per-page mute and tells it the volume it plays at, and sets the volume of the audio
/// sessions of this renderer's process tree to the level the set, the role and the wallpaper volume ask for (PLAY-02, D-06,
/// D-02, D-045). The sessions are changed by one worker thread that exists only while a level is wanted: a renderer at full
/// volume that plays the sound has no thread and no timer (low resource use).
pub struct AudioController {
    platform: Arc<dyn Platform>,
    /// The engine whose page is muted; given up by [`AudioController::stop`].
    engine: Mutex<Option<Arc<dyn Engine>>>,
    /// The process whose tree is changed: this renderer, never a value that came over IPC (T-04-112).
    root: u32,
    period: Duration,
    /// Whether the page applies the volume itself (a generated page): the sessions are left alone and the engine gets
    /// the global volume.
    page_applies: bool,
    wanted: Mutex<Wanted>,
    /// What the engine was last told; held for a whole update, so quick changes apply in the order they arrived.
    applied: Mutex<Applied>,
    worker: Mutex<Option<Worker>>,
    /// Set by the worker when the OS cannot set a session volume: no session is tried again, the page mute still works.
    unsupported: Arc<AtomicBool>,
    stopped: AtomicBool,
}

impl AudioController {
    /// A controller for the process `root` whose page `engine` shows. `set` is the Sucrose set's values for a theme that
    /// has one, `global` the wallpaper volume the engine started with. A state that needs a mute, a volume or a session
    /// level is applied at once.
    #[must_use]
    pub fn new(
        platform: Arc<dyn Platform>,
        engine: Arc<dyn Engine>,
        root: u32,
        period: Duration,
        global: u8,
        set: Option<SucroseLevels>,
        page_applies: bool,
    ) -> Self {
        let controller = Self {
            platform,
            engine: Mutex::new(Some(engine)),
            root,
            period,
            page_applies,
            wanted: Mutex::new(Wanted {
                global,
                set,
                follower: false,
            }),
            applied: Mutex::new(Applied {
                muted: false,
                volume: global.min(100),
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
    /// while the sessions still exist; later changes do nothing. The page needs no unmute: it ends with the renderer.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.engine.lock().unwrap_or_else(PoisonError::into_inner).take();
        let worker = self.worker.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(worker) = worker {
            let _ = worker.sender.send(Message::Stop);
            if worker.handle.join().is_err() {
                tracing::warn!("the audio level thread panicked");
            }
        }
    }

    /// Works out the state again, tells the engine what changed (the mute, then the volume) and hands the session level to
    /// the worker, starting the worker when a level is wanted.
    fn update(&self) {
        if self.stopped.load(Ordering::SeqCst) {
            return;
        }
        let mut applied = self.applied.lock().unwrap_or_else(PoisonError::into_inner);
        let wanted = *self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
        let state = audio_state(wanted.global, wanted.set, wanted.follower, self.page_applies);
        let engine = self.engine.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(engine) = engine {
            if state.muted != applied.muted {
                applied.muted = state.muted;
                match engine.set_page_mute(state.muted) {
                    Ok(()) => tracing::info!(muted = state.muted, "page muted"),
                    Err(error) => tracing::debug!(%error, muted = state.muted, "the page cannot be muted"),
                }
            }
            let volume = engine_volume(wanted.global, wanted.set, state, self.page_applies);
            if volume != applied.volume {
                applied.volume = volume;
                if let Err(error) = engine.set_volume(volume) {
                    tracing::warn!(%error, volume, "cannot change the volume");
                }
            }
        }
        self.set_session(state.session);
    }

    /// Hands the session level to the worker (`None` gives the sessions their full volume back), starting the worker when
    /// a level is wanted.
    fn set_session(&self, level: Option<f32>) {
        if self.unsupported.load(Ordering::SeqCst) {
            return;
        }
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
    // A session is never muted (D-045); the call clears a mute a former run left.
    match platform.set_process_tree_volume(root, level, false) {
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
    use sucrose_core::settings::Stretch;
    use sucrose_engine::{EngineClock, EngineError, PauseLevel};
    use sucrose_ipc::protocol::PlaybackSettings;

    use super::*;

    fn levels(volume: f64, muted: bool) -> Option<SucroseLevels> {
        Some(SucroseLevels { volume, muted })
    }

    fn state(session: Option<f32>, muted: bool) -> AudioState {
        AudioState { session, muted }
    }

    #[test]
    fn the_session_level_is_the_wallpaper_volume_times_the_sets_volume() {
        assert_eq!(
            audio_state(100, levels(50.0, false), false, false),
            state(Some(0.5), false)
        );
        assert_eq!(
            audio_state(50, levels(50.0, false), false, false),
            state(Some(0.25), false)
        );
        assert_eq!(
            audio_state(40, levels(100.0, false), false, false),
            state(Some(0.4), false)
        );
        assert_eq!(audio_state(50, None, false, false), state(Some(0.5), false));
    }

    #[test]
    fn silence_is_a_page_mute_and_never_a_session_level() {
        // Every mute rule: a level of 0 (global or set), the set's mute, a follower.
        assert_eq!(audio_state(0, None, false, false), state(None, true));
        assert_eq!(audio_state(100, levels(0.0, false), false, false), state(None, true));
        assert_eq!(audio_state(100, levels(100.0, true), false, false), state(None, true));
        assert_eq!(audio_state(80, levels(30.0, true), false, false), state(None, true));
        assert_eq!(audio_state(100, None, true, false), state(None, true));
        assert_eq!(audio_state(100, levels(100.0, false), true, false), state(None, true));
        assert_eq!(audio_state(0, levels(50.0, false), true, false), state(None, true));
    }

    #[test]
    fn a_generated_page_gets_no_session_level_and_the_same_mute_rules() {
        assert_eq!(audio_state(50, None, false, true), state(None, false));
        assert_eq!(audio_state(0, None, false, true), state(None, true));
        assert_eq!(audio_state(100, None, true, true), state(None, true));
    }

    #[test]
    fn full_volume_that_is_not_silenced_changes_nothing() {
        assert_eq!(audio_state(100, levels(100.0, false), false, false), state(None, false));
        assert_eq!(
            audio_state(100, Some(SucroseLevels::default()), false, false),
            state(None, false)
        );
        assert_eq!(audio_state(100, None, false, false), state(None, false));
    }

    #[test]
    fn a_volume_outside_the_range_is_held_to_it_and_a_global_above_100_counts_as_100() {
        assert_eq!(audio_state(100, levels(250.0, false), false, false), state(None, false));
        assert_eq!(audio_state(100, levels(-5.0, false), false, false), state(None, true));
        assert_eq!(
            audio_state(200, levels(50.0, false), false, false),
            state(Some(0.5), false)
        );
        assert_eq!(
            audio_state(100, levels(f64::NAN, false), false, false),
            state(None, true),
            "not a number is silence"
        );
    }

    #[test]
    fn the_engine_volume_is_what_the_user_hears_and_zero_while_silenced() {
        let volume = |global, set, follower, page_applies| {
            engine_volume(
                global,
                set,
                audio_state(global, set, follower, page_applies),
                page_applies,
            )
        };
        assert_eq!(volume(80, None, false, false), 80);
        assert_eq!(volume(50, levels(50.0, false), false, false), 25);
        assert_eq!(volume(80, levels(50.0, true), false, false), 0);
        assert_eq!(volume(80, None, true, false), 0);
        assert_eq!(volume(0, None, false, false), 0);
        assert_eq!(volume(200, None, false, false), 100);
        assert_eq!(
            volume(80, None, true, true),
            80,
            "a generated page is silenced by its own audio flag"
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

    /// An engine that records the mutes and volumes it is told.
    #[derive(Default)]
    struct Page {
        mutes: Mutex<Vec<bool>>,
        volumes: Mutex<Vec<u8>>,
    }

    impl Page {
        fn mutes(&self) -> Vec<bool> {
            self.mutes.lock().unwrap_or_else(PoisonError::into_inner).clone()
        }

        fn volumes(&self) -> Vec<u8> {
            self.volumes.lock().unwrap_or_else(PoisonError::into_inner).clone()
        }
    }

    impl Engine for Page {
        fn name(&self) -> &'static str {
            "page"
        }

        fn set_paused(&self, _paused: bool, _level: PauseLevel) -> Result<(), EngineError> {
            Ok(())
        }

        fn set_volume(&self, volume: u8) -> Result<(), EngineError> {
            self.volumes.lock().unwrap_or_else(PoisonError::into_inner).push(volume);
            Ok(())
        }

        fn set_loop(&self, _looping: bool) -> Result<(), EngineError> {
            Ok(())
        }

        fn set_stretch(&self, _stretch: Stretch) -> Result<(), EngineError> {
            Ok(())
        }

        fn set_page_mute(&self, muted: bool) -> Result<(), EngineError> {
            self.mutes.lock().unwrap_or_else(PoisonError::into_inner).push(muted);
            Ok(())
        }

        fn load_source(&self, _source: &std::path::Path, _settings: &PlaybackSettings) -> Result<(), EngineError> {
            Err(EngineError::Unsupported {
                what: "a source".to_owned(),
            })
        }

        fn clock(&self) -> Option<&dyn EngineClock> {
            None
        }
    }

    const PERIOD: Duration = Duration::from_millis(20);

    fn controller_for(
        recorder: &Arc<Recorder>,
        page: &Arc<Page>,
        global: u8,
        set: Option<SucroseLevels>,
        page_applies: bool,
    ) -> AudioController {
        AudioController::new(
            Arc::clone(recorder) as Arc<dyn Platform>,
            Arc::clone(page) as Arc<dyn Engine>,
            4242,
            PERIOD,
            global,
            set,
            page_applies,
        )
    }

    fn controller(
        recorder: &Arc<Recorder>,
        page: &Arc<Page>,
        global: u8,
        set: Option<SucroseLevels>,
    ) -> AudioController {
        controller_for(recorder, page, global, set, false)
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
    fn a_renderer_at_full_volume_that_plays_the_sound_has_no_thread_makes_no_call_and_tells_the_page_nothing() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, levels(100.0, false));
        audio.set_global(100);
        audio.set_global(100);
        settle();

        assert!(recorder.calls().is_empty());
        assert!(page.mutes().is_empty() && page.volumes().is_empty());
        assert!(
            audio.worker.lock().unwrap_or_else(PoisonError::into_inner).is_none(),
            "no worker, no timer"
        );
        let without_set = controller(&recorder, &page, 100, None);
        settle();
        assert!(recorder.calls().is_empty());
        assert!(page.mutes().is_empty() && page.volumes().is_empty());
        assert!(
            without_set
                .worker
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_none()
        );
    }

    #[test]
    fn the_global_volume_of_a_page_without_a_set_reaches_the_sessions_and_the_page() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, None);

        audio.set_global(50);
        audio.set_global(50);
        let calls = wait_for(&recorder, |calls| !calls.is_empty());

        assert_eq!(calls.first(), Some(&(4242, 0.5, false)), "{calls:?}");
        assert_eq!(page.volumes(), [50], "a repeated equal volume changes nothing");
        assert!(page.mutes().is_empty());
        audio.stop();
    }

    #[test]
    fn a_global_volume_of_zero_mutes_the_page_and_sets_no_session_level() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, None);

        audio.set_global(0);
        settle();

        assert_eq!(page.mutes(), [true]);
        assert_eq!(page.volumes(), [0]);
        assert!(recorder.calls().is_empty(), "no session was ever set");
        audio.set_global(100);
        assert_eq!(page.mutes(), [true, false]);
        assert_eq!(page.volumes(), [0, 100]);
        audio.stop();
    }

    #[test]
    fn the_set_volume_reaches_the_sessions_of_this_process_and_is_set_again_for_a_session_that_opens_later() {
        let recorder = Recorder::new(2, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, Some(SucroseLevels::default()));
        assert!(audio.apply_change("volume", r#"{"type":"slider","value":50}"#));

        let calls = wait_for(&recorder, |calls| calls.len() >= 4);

        assert!(calls.len() >= 4, "set at once and again every period: {calls:?}");
        assert!(calls.iter().all(|call| *call == (4242, 0.5, false)), "{calls:?}");
        assert_eq!(page.volumes(), [50], "the page reads the volume the user hears");
        audio.stop();
    }

    #[test]
    fn mute_silences_the_page_without_a_session_mute_and_unmuting_gives_the_set_volume_back() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, levels(80.0, false));
        wait_for(&recorder, |calls| !calls.is_empty());

        assert!(audio.apply_change("muted", r#"{"type":"checkbox","value":true}"#));
        let calls = wait_for(&recorder, |calls| calls.last() == Some(&(4242, 1.0, false)));
        assert_eq!(
            calls.last(),
            Some(&(4242, 1.0, false)),
            "the sessions are given back: {calls:?}"
        );
        assert_eq!(page.mutes(), [true]);
        assert_eq!(page.volumes(), [80, 0]);

        assert!(audio.apply_change("muted", r#"{"type":"checkbox","value":false}"#));
        let calls = wait_for(&recorder, |calls| calls.last() == Some(&(4242, 0.8, false)));

        assert_eq!(calls.last(), Some(&(4242, 0.8, false)), "{calls:?}");
        assert!(calls.iter().all(|call| !call.2), "a session is never muted: {calls:?}");
        assert_eq!(page.mutes(), [true, false]);
        assert_eq!(page.volumes(), [80, 0, 80]);
        audio.stop();
    }

    #[test]
    fn going_back_to_full_volume_restores_the_sessions_once_and_the_timer_stops() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, levels(30.0, false));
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
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, None);

        audio.set_follower(true);
        assert_eq!(page.mutes(), [true]);
        assert_eq!(page.volumes(), [0]);
        settle();
        assert!(recorder.calls().is_empty(), "a follower's sessions are not touched");

        audio.set_follower(false);
        assert_eq!(page.mutes(), [true, false]);
        assert_eq!(page.volumes(), [0, 100]);
        audio.stop();
    }

    #[test]
    fn a_generated_page_keeps_its_own_volume_and_gets_the_global_volume_and_the_mute_rules() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller_for(&recorder, &page, 100, None, true);

        audio.set_global(60);
        audio.set_follower(true);
        audio.set_follower(false);
        audio.set_global(0);
        settle();

        assert!(
            recorder.calls().is_empty(),
            "the page applies the volume, the sessions are left alone"
        );
        assert_eq!(page.volumes(), [60, 0], "the engine gets the global volume, as before");
        assert_eq!(page.mutes(), [true, false, true]);
        audio.stop();
    }

    #[test]
    fn quick_changes_apply_in_arrival_order_and_the_last_one_wins() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, None);

        audio.set_global(50);
        audio.set_global(0);
        audio.set_global(30);
        let calls = wait_for(&recorder, |calls| calls.last() == Some(&(4242, 0.3, false)));

        assert_eq!(calls.last(), Some(&(4242, 0.3, false)), "{calls:?}");
        assert_eq!(page.mutes(), [true, false]);
        assert_eq!(page.volumes(), [50, 0, 30]);
        audio.stop();
    }

    #[test]
    fn a_page_that_opens_no_session_gets_calls_and_no_error() {
        let recorder = Recorder::new(0, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, levels(50.0, false));

        let calls = wait_for(&recorder, |calls| calls.len() >= 3);

        assert!(calls.len() >= 3, "the controller keeps trying: {calls:?}");
        audio.stop();
    }

    #[test]
    fn where_the_os_cannot_set_session_volumes_one_call_is_made_and_the_page_mute_still_works() {
        let recorder = Recorder::new(0, true);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, levels(50.0, false));
        wait_for(&recorder, |calls| !calls.is_empty());
        settle();

        audio.set_global(30);
        audio.set_follower(true);
        settle();

        assert_eq!(recorder.calls().len(), 1, "{:?}", recorder.calls());
        assert_eq!(page.mutes(), [true]);
    }

    #[test]
    fn stopping_restores_the_sessions_once_and_later_changes_do_nothing() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, levels(50.0, false));
        wait_for(&recorder, |calls| !calls.is_empty());

        audio.stop();
        let calls = recorder.calls();
        assert_eq!(calls.last(), Some(&(4242, 1.0, false)), "{calls:?}");
        let (mutes, volumes) = (page.mutes(), page.volumes());
        audio.set_global(10);
        audio.apply_change("muted", r#"{"type":"checkbox","value":true}"#);
        settle();

        assert_eq!(recorder.calls(), calls);
        assert_eq!((page.mutes(), page.volumes()), (mutes, volumes));
    }

    #[test]
    fn a_change_that_is_not_of_the_set_is_not_taken() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let with_set = controller(&recorder, &page, 100, Some(SucroseLevels::default()));
        let without_set = controller(&recorder, &page, 100, None);

        assert!(!with_set.apply_change("brightness", r#"{"type":"slider","value":20}"#));
        assert!(!without_set.apply_change("volume", r#"{"type":"slider","value":20}"#));
        assert!(with_set.has_set() && !without_set.has_set());
        settle();
        assert!(recorder.calls().is_empty());
    }
}
