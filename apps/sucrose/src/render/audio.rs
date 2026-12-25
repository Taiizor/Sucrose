//! The renderer's audio controller (PROP-05, PLAY-02, D-06, D-045, Phase 2 D-02, D-04): the volume of the audio sessions of
//! this renderer's own process tree (the renderer and the web engine processes it started), which is how the global wallpaper
//! volume reaches the page of a Web theme or a URL and how the Sucrose set of a theme without its own file is applied, and
//! the per-page mute of the web engine, which is how a follower of a Duplicate group, a muted set and a volume of 0 stay
//! silent whatever page is shown. A session is never muted (Windows keeps a session's mute per executable and a killed
//! renderer would leave it behind, D-045); a mute lives in the page, which ends with the renderer. Full volume is a level
//! the sessions are given too: Windows starts a new session at the level it last kept for the executable, and a renderer
//! killed with its service (the job ends the whole tree, nothing restores) leaves a lower level there, which every later
//! `sucrose.exe` session inherits, mpv's included (debug first-start-volume-quieter). An engine that plays through its own
//! player (mpv) gets a controller that only keeps its sessions at full volume while it plays the sound. A program an
//! Application wallpaper runs plays through its own audio sessions, which sit in this renderer's process tree: its
//! controller gives them the global volume as the master, level 0 for a follower of a Duplicate group, for a global volume
//! of 0 (which is how the two sound rules silence) and while the wallpaper is paused, and never mutes a session (PLAY-02..05).
//! A WebView2 theme page takes its level from Sucrose's page script instead ([`VolumeAt::PageScript`], FLAG-04-51): the
//! sessions belong to the `msedgewebview2.exe` that other WebView2 applications share, so they stay at full level and a
//! renderer killed with its service leaves no lowered level behind. A CEF theme page does the same where the OS has no
//! volume per process (macOS). Where there is none, a controller whose page applies its level itself starts no worker,
//! and the built-in video player and libVLC take the level as their player's own volume ([`VolumeAt::Engine`]).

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

/// Where the 0..100 level (the wallpaper volume times the Sucrose set's or the global volume) is applied (D-045).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeAt {
    /// On the audio sessions of this renderer's process tree: CEF's theme pages on Windows, whose sessions belong to
    /// `sucrose.exe` alone, libVLC and Media Foundation. The engine is told the volume the user hears.
    Sessions,
    /// In a generated Gif, Video or YouTube page, which applies the volume itself: the sessions stay at full level and the
    /// engine is told the global volume.
    GeneratedPage,
    /// In the page script of a theme page: a WebView2 one (FLAG-04-51), whose sessions belong to the
    /// `msedgewebview2.exe` the other WebView2 applications share and a killed renderer can restore nothing, so they stay
    /// at full level, and a CEF one where the OS has no volume per process (macOS). The engine is told the volume the user
    /// hears, which the page script applies as the factor of the page and its frames and which a theme reads as
    /// `VolumeLevel`.
    PageScript,
    /// In the engine's own volume: the built-in video player and libVLC on macOS, where the OS has no volume per process.
    /// The sessions are left alone and the engine is told the volume the user hears.
    Engine,
}

impl VolumeAt {
    /// Whether the sessions of the renderer are kept at full level because the page applies the level.
    const fn sessions_at_full_level(self) -> bool {
        !matches!(self, Self::Sessions)
    }
}

/// What the controller asks of the audio sessions and of the page for one state of the settings, the set and the role.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioState {
    /// The level the sessions of this renderer should have, above 0.0 and up to 1.0 (full volume, also for a page that
    /// applies the volume itself), or `None` to leave them alone while the page is muted.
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
/// `follower` whether another renderer of the group plays the sound, `at` where the level is applied (a generated Gif, Video
/// or YouTube page and a WebView2 theme page apply it in the page, so the volume is not applied twice). The page is muted for a
/// follower, a global volume of 0, a muted set and a set volume of 0; a muted page gets no session level. Otherwise the
/// sessions get the global volume times the set's volume, full volume included: a session does not start at full volume
/// but at the level Windows kept for the executable. A page that applies the volume itself has its sessions at full
/// volume.
#[must_use]
pub fn audio_state(global: u8, set: Option<SucroseLevels>, follower: bool, at: VolumeAt) -> AudioState {
    let global = global.min(100);
    let volume = set_volume_of(set);
    let muted = follower || global == 0 || set.is_some_and(|set| set.muted) || volume <= 0.0;
    let level = if at.sessions_at_full_level() {
        1.0
    } else {
        f64::from(global) / 100.0 * volume / 100.0
    };
    // An engine that carries the level itself leaves the sessions alone.
    let session = (!muted && at != VolumeAt::Engine).then_some(level as f32);
    AudioState { session, muted }
}

/// The volume the engine is told (0 to 100), which a theme page reads as `VolumeLevel`: what the user hears, 0 while the
/// page is silenced. A page that applies the volume itself is told the global volume, as before: it is silenced by its own
/// audio flag.
fn engine_volume(global: u8, set: Option<SucroseLevels>, state: AudioState, at: VolumeAt) -> u8 {
    let global = global.min(100);
    if at == VolumeAt::GeneratedPage {
        return global;
    }
    if state.muted {
        return 0;
    }
    (f64::from(global) * set_volume_of(set) / 100.0)
        .round()
        .clamp(0.0, 100.0) as u8
}

/// How often the sessions are set again while a level below full volume is wanted and they have it: a page can open a new
/// audio session at any time, and Chromium sets the volume of a stream it creates itself.
pub const REAPPLY: Duration = Duration::from_secs(2);

/// While no session has the wanted level yet, the first try after a change waits the period over this (0.25 s for
/// [`REAPPLY`]), and each further try twice as long: a session opens a moment after the page or the player starts its
/// sound, and the level Windows kept would play until it is set.
const FIRST_RETRY_DIVISOR: u32 = 8;

/// How many times the wait for a session that should get full volume doubles past the period: up to the period times
/// 2^FULL_RETRY_DOUBLINGS (64 s for [`REAPPLY`]). A renderer whose page or video plays no sound has no session to set, so
/// it looks less and less often; a level below full volume is tried again every period at most.
const FULL_RETRY_DOUBLINGS: u32 = 5;

/// The level of full volume.
const FULL: f32 = 1.0;

/// The level the audio sessions of an Application wallpaper's process tree get (PLAY-02..05, D-02, D-045): the global volume
/// (0 to 100, a larger value counts as 100) for the master, and 0 for a follower of a Duplicate group, for a global volume
/// of 0 (the sound rules silence through it) and while the wallpaper is paused. It is a level of the session, never a mute:
/// Windows keeps a session's mute per executable, and a killed renderer would leave the program muted for good.
#[must_use]
pub fn application_level(global: u8, follower: bool, paused: bool) -> f32 {
    if follower || paused || global == 0 {
        return 0.0;
    }
    (f32::from(global.min(100)) / 100.0).clamp(0.0, FULL)
}

/// Whether no audio session has to be touched: the OS has no volume per process and the level is applied by the page or
/// the player itself ([`VolumeAt::sessions_at_full_level`]), so there is nothing to keep at full volume and nothing to
/// report. A level that needs a session is still tried once, and its failure is logged.
fn no_session_is_needed(platform: &dyn Platform, at: VolumeAt) -> bool {
    at.sessions_at_full_level() && !platform.capabilities().audio_session_volume
}

/// The wait before the next try to set sessions that do not have the level yet: after a change (`waited` is `None`) a
/// fraction of the period, then twice the last wait, up to the period for a level below full volume and up to the full
/// volume cap otherwise.
fn retry_wait(waited: Option<Duration>, period: Duration, full: bool) -> Duration {
    let first = period / FIRST_RETRY_DIVISOR;
    let cap = if full {
        period * 2_u32.pow(FULL_RETRY_DOUBLINGS)
    } else {
        period
    };
    waited.map_or(first, |waited| waited * 2).clamp(first, cap)
}

/// What the controller knows and the level follows from.
#[derive(Debug, Clone, Copy)]
struct Wanted {
    /// The wallpaper volume of the settings, 0 to 100.
    global: u8,
    /// The values of the Sucrose set, for a theme that has one.
    set: Option<SucroseLevels>,
    /// Whether another renderer of the group plays the sound.
    follower: bool,
    /// Whether the wallpaper is paused; only an Application controller silences its program for it.
    paused: bool,
}

/// What the worker thread is told.
enum Message {
    /// The level the sessions should have now; `None` leaves them alone (a level below full volume this worker set is
    /// given back first) and stops the re-applying.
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
/// D-02, D-045). The sessions are changed by one worker thread, started the first time a level is wanted. A level below
/// full volume is set again every period; full volume is set until a session has it and then left (a renderer that plays
/// no sound tries less and less often), so a renderer at full volume runs no timer once its sessions have it.
pub struct AudioController {
    platform: Arc<dyn Platform>,
    /// The engine whose page is muted; given up by [`AudioController::stop`].
    engine: Mutex<Option<Arc<dyn Engine>>>,
    /// The process whose tree is changed: this renderer, never a value that came over IPC (T-04-112).
    root: u32,
    period: Duration,
    /// Where the level is applied: a page that applies it itself (a generated page, a WebView2 theme page, or a player) has
    /// its sessions kept at full volume.
    at: VolumeAt,
    /// Whether the engine's mute and volume are this controller's (a web engine); `false` for a player's controller.
    drives_engine: bool,
    /// Whether the engine takes the changes of the set's other controls (libVLC's picture and speed): the controller only
    /// carries `volume` and `mute`, which are the audio sessions', and the engine gets the rest.
    engine_set: bool,
    /// Whether this controller belongs to an Application wallpaper: its program's sessions get a level in every state
    /// (0 included), never a mute, and a pause silences them ([`application_level`]).
    application: bool,
    wanted: Mutex<Wanted>,
    /// What the engine was last told; held for a whole update, so quick changes apply in the order they arrived.
    applied: Mutex<Applied>,
    worker: Mutex<Option<Worker>>,
    /// Set when no session volume is to be tried (again): by the worker when the OS cannot set one, and from the start for
    /// a page that applies its level itself on an OS without volumes per process. The page mute still works.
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
        at: VolumeAt,
    ) -> Self {
        let unsupported = no_session_is_needed(platform.as_ref(), at);
        let controller = Self {
            platform,
            engine: Mutex::new(Some(engine)),
            root,
            period,
            at,
            drives_engine: true,
            engine_set: false,
            application: false,
            wanted: Mutex::new(Wanted {
                global,
                set,
                follower: false,
                paused: false,
            }),
            applied: Mutex::new(Applied {
                muted: false,
                volume: global.min(100),
            }),
            worker: Mutex::new(None),
            unsupported: Arc::new(AtomicBool::new(unsupported)),
            stopped: AtomicBool::new(false),
        };
        controller.update();
        controller
    }

    /// A controller for a renderer whose engine plays through its own player and applies the volume there (mpv): it only
    /// keeps the audio sessions of the process `root` at full volume while this renderer plays the sound, so a level Windows
    /// kept for the executable does not lower the wallpaper. It tells no engine anything, and it starts as a follower: the
    /// renderer plays the sound once the service names it the master.
    #[must_use]
    pub fn for_player(platform: Arc<dyn Platform>, root: u32, period: Duration) -> Self {
        let unsupported = no_session_is_needed(platform.as_ref(), VolumeAt::GeneratedPage);
        Self {
            platform,
            engine: Mutex::new(None),
            root,
            period,
            at: VolumeAt::GeneratedPage,
            drives_engine: false,
            engine_set: false,
            application: false,
            wanted: Mutex::new(Wanted {
                global: 100,
                set: None,
                follower: true,
                paused: false,
            }),
            applied: Mutex::new(Applied {
                muted: true,
                volume: 100,
            }),
            worker: Mutex::new(None),
            unsupported: Arc::new(AtomicBool::new(unsupported)),
            stopped: AtomicBool::new(false),
        }
    }

    /// A controller for the renderer of an Application wallpaper: the audio sessions of the process `root`'s tree (the
    /// program included) get the level [`application_level`] says, and nothing is told to an engine, a program has no volume
    /// of its own to set (PLAY-02..04, D-02, D-045). `global` is the wallpaper volume the renderer started with. It starts as a
    /// follower, so the program is silent until the service names this renderer the master, and the level is applied at once.
    #[must_use]
    pub fn for_application(platform: Arc<dyn Platform>, root: u32, period: Duration, global: u8) -> Self {
        let controller = Self {
            platform,
            engine: Mutex::new(None),
            root,
            period,
            at: VolumeAt::GeneratedPage,
            drives_engine: false,
            engine_set: false,
            application: true,
            wanted: Mutex::new(Wanted {
                global,
                set: None,
                follower: true,
                paused: false,
            }),
            applied: Mutex::new(Applied {
                muted: true,
                volume: global.min(100),
            }),
            worker: Mutex::new(None),
            unsupported: Arc::new(AtomicBool::new(false)),
            stopped: AtomicBool::new(false),
        };
        controller.update();
        controller
    }

    /// Marks the set as the player's own (libVLC): the controller carries its `volume` and `mute` (on the sessions, or in
    /// the engine's own volume where the OS has no volume per process) and the engine takes every other control (PROP-05,
    /// D-06).
    #[must_use]
    pub fn with_engine_set(mut self) -> Self {
        self.engine_set = true;
        self
    }

    /// Whether the engine takes the changes of the set's other controls, the controller only carrying `volume` and `mute`.
    #[must_use]
    pub fn engine_set(&self) -> bool {
        self.engine_set
    }

    /// Whether the volume and the role are this controller's and not the engine's: it tells a web engine its mute and
    /// volume and carries an Application's volume on the program's sessions; for a player (mpv) it only keeps the sessions.
    #[must_use]
    pub fn controls_engine(&self) -> bool {
        self.drives_engine || self.application
    }

    /// Whether this renderer has a Sucrose set (its property changes are the controller's, not the page's).
    #[must_use]
    pub fn has_set(&self) -> bool {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner).set.is_some()
    }

    /// A Use in place gave the renderer a new theme: its set's volume and mute replace the old ones at once (D-050). The
    /// session level and the player's track mute follow, never a session mute (D-045). Nothing happens for a controller
    /// without a set.
    pub fn replace_set_levels(&self, levels: SucroseLevels) {
        {
            let mut wanted = self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
            if wanted.set.is_none() {
                return;
            }
            wanted.set = Some(levels);
        }
        self.update();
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

    /// The wallpaper was paused or resumed. Only an Application's controller acts on it: a program cannot be paused from
    /// outside (PLAY-05), so its sound is silenced while it is paused and comes back with the resume; every other engine
    /// pauses its own playback.
    pub fn set_paused(&self, paused: bool) {
        if !self.application {
            return;
        }
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner).paused = paused;
        self.update();
    }

    /// A property change of the editor (`ToRenderer::ApplyProperty`). Returns whether it was one of the Sucrose set.
    pub fn apply_change(&self, key: &str, control_json: &str) -> bool {
        // The players' sets (mpv, libVLC) call the checkbox `mute`, the Sucrose set `muted`.
        let key = if self.engine_set && key == "mute" { "muted" } else { key };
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
        if self.application {
            let wanted = *self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
            self.set_session(Some(application_level(wanted.global, wanted.follower, wanted.paused)));
            return;
        }
        let mut applied = self.applied.lock().unwrap_or_else(PoisonError::into_inner);
        let wanted = *self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
        let state = audio_state(wanted.global, wanted.set, wanted.follower, self.at);
        let engine = self.engine.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(engine) = engine {
            if state.muted != applied.muted {
                applied.muted = state.muted;
                match engine.set_page_mute(state.muted) {
                    Ok(()) => tracing::info!(muted = state.muted, "page muted"),
                    Err(error) => tracing::debug!(%error, muted = state.muted, "the page cannot be muted"),
                }
            }
            let volume = engine_volume(wanted.global, wanted.set, state, self.at);
            if volume != applied.volume {
                applied.volume = volume;
                if let Err(error) = engine.set_volume(volume) {
                    tracing::warn!(%error, volume, "cannot change the volume");
                }
            }
        }
        self.set_session(state.session);
    }

    /// Hands the session level to the worker (`None` leaves the sessions alone once a lower level this worker set is given
    /// back), starting the worker when a level is wanted.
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

/// One call of the platform and what is logged about it: how many sessions it set (0 when it failed for now), `None` when
/// the OS cannot set a session volume at all.
fn apply_level(
    platform: &dyn Platform,
    root: u32,
    unsupported: &AtomicBool,
    logged: &mut Option<(usize, i32)>,
    level: f32,
    restoring: bool,
) -> Option<usize> {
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
            Some(sessions)
        }
        Err(PlatformError::Unsupported(what)) => {
            tracing::info!(
                what,
                "the per-wallpaper volume of web pages is not available on this OS"
            );
            unsupported.store(true, Ordering::SeqCst);
            None
        }
        Err(error) => {
            tracing::debug!(%error, "the audio sessions could not be set, trying again");
            Some(0)
        }
    }
}

/// The worker: applies the level it is told and gives a level below full volume back when none is wanted any more or the
/// renderer ends. A level below full volume is applied again every `period` once a session has it; full volume is applied
/// until a session has it and then left; while no session has it, the tries come quickly at first and then less often
/// (see [`retry_wait`]).
fn work(
    platform: &dyn Platform,
    root: u32,
    period: Duration,
    receiver: &mpsc::Receiver<Message>,
    unsupported: &AtomicBool,
) {
    let mut wanted: Option<f32> = None;
    // Whether the sessions of this renderer hold a level below full volume that this worker set.
    let mut changed = false;
    // When the wanted level is to be applied again: `None` waits for the next message only.
    let mut next: Option<Duration> = None;
    // The last (session count, level in hundredths) that was logged, so a steady level logs once.
    let mut logged: Option<(usize, i32)> = None;
    let apply = |logged: &mut Option<(usize, i32)>, level: f32, restoring: bool| {
        apply_level(platform, root, unsupported, logged, level, restoring)
    };
    loop {
        let message = match next {
            Some(wait) => match receiver.recv_timeout(wait) {
                Ok(message) => Some(message),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => Some(Message::Stop),
            },
            None => Some(receiver.recv().unwrap_or(Message::Stop)),
        };
        // The wait before this try: `None` for a new level, the wait that ran out for a try after a timeout.
        let waited = match message {
            Some(Message::Level(level)) => {
                wanted = level;
                if level.is_none() {
                    next = None;
                    if changed {
                        changed = false;
                        logged = None;
                        let _ = apply(&mut logged, FULL, true);
                    }
                    continue;
                }
                None
            }
            Some(Message::Stop) => {
                if changed {
                    let _ = apply(&mut logged, FULL, true);
                }
                return;
            }
            None => next,
        };
        let Some(level) = wanted else {
            next = None;
            continue;
        };
        let Some(sessions) = apply(&mut logged, level, false) else {
            return;
        };
        changed = level < FULL;
        next = match (level < FULL, sessions > 0) {
            (true, true) => Some(period),
            // Windows keeps the level of a session; a new stream of the same process joins it.
            (false, true) => None,
            (below, false) => Some(retry_wait(waited, period, !below)),
        };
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
            audio_state(100, levels(50.0, false), false, VolumeAt::Sessions),
            state(Some(0.5), false)
        );
        assert_eq!(
            audio_state(50, levels(50.0, false), false, VolumeAt::Sessions),
            state(Some(0.25), false)
        );
        assert_eq!(
            audio_state(40, levels(100.0, false), false, VolumeAt::Sessions),
            state(Some(0.4), false)
        );
        assert_eq!(
            audio_state(50, None, false, VolumeAt::Sessions),
            state(Some(0.5), false)
        );
    }

    #[test]
    fn silence_is_a_page_mute_and_never_a_session_level() {
        // Every mute rule: a level of 0 (global or set), the set's mute, a follower.
        assert_eq!(audio_state(0, None, false, VolumeAt::Sessions), state(None, true));
        assert_eq!(
            audio_state(100, levels(0.0, false), false, VolumeAt::Sessions),
            state(None, true)
        );
        assert_eq!(
            audio_state(100, levels(100.0, true), false, VolumeAt::Sessions),
            state(None, true)
        );
        assert_eq!(
            audio_state(80, levels(30.0, true), false, VolumeAt::Sessions),
            state(None, true)
        );
        assert_eq!(audio_state(100, None, true, VolumeAt::Sessions), state(None, true));
        assert_eq!(
            audio_state(100, levels(100.0, false), true, VolumeAt::Sessions),
            state(None, true)
        );
        assert_eq!(
            audio_state(0, levels(50.0, false), true, VolumeAt::Sessions),
            state(None, true)
        );
    }

    #[test]
    fn a_generated_page_gets_full_volume_on_its_sessions_and_the_same_mute_rules() {
        // The page applies the volume itself; its sessions only have to be at full volume, whatever Windows kept.
        assert_eq!(
            audio_state(50, None, false, VolumeAt::GeneratedPage),
            state(Some(1.0), false)
        );
        assert_eq!(
            audio_state(100, None, false, VolumeAt::GeneratedPage),
            state(Some(1.0), false)
        );
        assert_eq!(audio_state(0, None, false, VolumeAt::GeneratedPage), state(None, true));
        assert_eq!(audio_state(100, None, true, VolumeAt::GeneratedPage), state(None, true));
    }

    #[test]
    fn full_volume_that_is_not_silenced_is_a_session_level_too() {
        // Windows starts a session at the level it kept for the executable, which a killed renderer can have left low.
        assert_eq!(
            audio_state(100, levels(100.0, false), false, VolumeAt::Sessions),
            state(Some(1.0), false)
        );
        assert_eq!(
            audio_state(100, Some(SucroseLevels::default()), false, VolumeAt::Sessions),
            state(Some(1.0), false)
        );
        assert_eq!(
            audio_state(100, None, false, VolumeAt::Sessions),
            state(Some(1.0), false)
        );
    }

    #[test]
    fn a_volume_outside_the_range_is_held_to_it_and_a_global_above_100_counts_as_100() {
        assert_eq!(
            audio_state(100, levels(250.0, false), false, VolumeAt::Sessions),
            state(Some(1.0), false)
        );
        assert_eq!(
            audio_state(100, levels(-5.0, false), false, VolumeAt::Sessions),
            state(None, true)
        );
        assert_eq!(
            audio_state(200, levels(50.0, false), false, VolumeAt::Sessions),
            state(Some(0.5), false)
        );
        assert_eq!(
            audio_state(100, levels(f64::NAN, false), false, VolumeAt::Sessions),
            state(None, true),
            "not a number is silence"
        );
    }

    #[test]
    fn the_engine_volume_is_what_the_user_hears_and_zero_while_silenced() {
        let volume = |global, set, follower, at| engine_volume(global, set, audio_state(global, set, follower, at), at);
        assert_eq!(volume(80, None, false, VolumeAt::Sessions), 80);
        assert_eq!(volume(50, levels(50.0, false), false, VolumeAt::Sessions), 25);
        assert_eq!(volume(80, levels(50.0, true), false, VolumeAt::Sessions), 0);
        assert_eq!(volume(80, None, true, VolumeAt::Sessions), 0);
        assert_eq!(volume(0, None, false, VolumeAt::Sessions), 0);
        assert_eq!(volume(200, None, false, VolumeAt::Sessions), 100);
        assert_eq!(
            volume(80, None, true, VolumeAt::GeneratedPage),
            80,
            "a generated page is silenced by its own audio flag"
        );
    }

    #[test]
    fn an_engine_that_carries_its_volume_is_told_what_the_person_hears() {
        assert_eq!(
            audio_state(80, None, false, VolumeAt::Engine),
            AudioState {
                session: None,
                muted: false
            }
        );
        // A platform that could set session volumes is not asked to.
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller_for(&recorder, &page, 80, levels(50.0, false), VolumeAt::Engine);
        audio.set_follower(true);
        audio.set_follower(false);
        audio.set_global(50);
        audio.set_global(0);
        audio.set_global(60);
        settle();

        assert_eq!(page.volumes(), [40, 0, 40, 25, 0, 30]);
        assert_eq!(page.mutes(), [true, false, true, false]);
        assert!(
            audio.worker.lock().unwrap_or_else(PoisonError::into_inner).is_none(),
            "no session worker starts"
        );
        audio.stop();
        assert_eq!(recorder.calls(), []);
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
            sucrose_platform::Capabilities {
                audio_session_volume: !self.unsupported,
                ..sucrose_platform::Capabilities::default()
            }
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
        at: VolumeAt,
    ) -> AudioController {
        AudioController::new(
            Arc::clone(recorder) as Arc<dyn Platform>,
            Arc::clone(page) as Arc<dyn Engine>,
            4242,
            PERIOD,
            global,
            set,
            at,
        )
    }

    fn controller(
        recorder: &Arc<Recorder>,
        page: &Arc<Page>,
        global: u8,
        set: Option<SucroseLevels>,
    ) -> AudioController {
        controller_for(recorder, page, global, set, VolumeAt::Sessions)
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
    fn a_renderer_at_full_volume_gives_its_sessions_full_volume_once_and_tells_the_page_nothing() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, levels(100.0, false));
        wait_for(&recorder, |calls| !calls.is_empty());
        settle();

        // A level Windows kept for the executable from a killed renderer would play otherwise (debug
        // first-start-volume-quieter); once a session has full volume nothing is set again.
        assert_eq!(recorder.calls(), [(4242, 1.0, false)]);
        assert!(page.mutes().is_empty() && page.volumes().is_empty());
        audio.stop();
        assert_eq!(
            recorder.calls(),
            [(4242, 1.0, false)],
            "nothing to restore at full volume"
        );

        let recorder = Recorder::new(1, false);
        let without_set = controller(&recorder, &page, 100, None);
        wait_for(&recorder, |calls| !calls.is_empty());
        settle();
        assert_eq!(recorder.calls(), [(4242, 1.0, false)]);
        assert!(page.mutes().is_empty() && page.volumes().is_empty());
        without_set.stop();
    }

    #[test]
    fn full_volume_is_tried_again_while_no_session_has_it() {
        let recorder = Recorder::new(0, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, None);

        let calls = wait_for(&recorder, |calls| calls.len() >= 3);

        assert!(calls.len() >= 3, "the controller keeps trying: {calls:?}");
        assert!(calls.iter().all(|call| *call == (4242, 1.0, false)), "{calls:?}");
        audio.stop();
    }

    #[test]
    fn the_global_volume_of_a_page_without_a_set_reaches_the_sessions_and_the_page() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, None);

        audio.set_global(50);
        audio.set_global(50);
        let calls = wait_for(&recorder, |calls| calls.contains(&(4242, 0.5, false)));

        assert!(calls.contains(&(4242, 0.5, false)), "{calls:?}");
        assert!(
            calls
                .iter()
                .all(|call| [(4242, 1.0, false), (4242, 0.5, false)].contains(call)),
            "{calls:?}"
        );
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
        assert!(
            recorder.calls().iter().all(|call| *call == (4242, 1.0, false)),
            "the sessions only ever got the full volume of the start: {:?}",
            recorder.calls()
        );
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

        let halves = |calls: &[(u32, f32, bool)]| calls.iter().filter(|call| **call == (4242, 0.5, false)).count();
        let calls = wait_for(&recorder, |calls| halves(calls) >= 4);

        assert!(halves(&calls) >= 4, "set at once and again every period: {calls:?}");
        let first = calls.iter().position(|call| *call == (4242, 0.5, false)).unwrap_or(0);
        assert!(
            calls[..first].iter().all(|call| *call == (4242, 1.0, false)),
            "before the change only the full volume of the start: {calls:?}"
        );
        assert!(
            calls[first..].iter().all(|call| *call == (4242, 0.5, false)),
            "{calls:?}"
        );
        assert_eq!(page.volumes(), [50], "the page reads the volume the user hears");
        audio.stop();
    }

    #[test]
    fn replacing_the_set_levels_changes_the_session_level_and_the_mute_at_once() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, levels(80.0, false)).with_engine_set();
        wait_for(&recorder, |calls| calls.last() == Some(&(4242, 0.8, false)));

        audio.replace_set_levels(SucroseLevels {
            volume: 30.0,
            muted: false,
        });
        let calls = wait_for(&recorder, |calls| calls.last() == Some(&(4242, 0.3, false)));
        assert_eq!(
            calls.last(),
            Some(&(4242, 0.3, false)),
            "the new theme's volume: {calls:?}"
        );
        assert_eq!(page.volumes(), [80, 30]);

        audio.replace_set_levels(SucroseLevels {
            volume: 30.0,
            muted: true,
        });
        let calls = wait_for(&recorder, |calls| calls.last() == Some(&(4242, 1.0, false)));
        assert_eq!(
            calls.last(),
            Some(&(4242, 1.0, false)),
            "the sessions are given back: {calls:?}"
        );
        assert_eq!(page.mutes(), [true], "libVLC's track is muted by the new theme's mute");
        assert!(calls.iter().all(|call| !call.2), "a session is never muted: {calls:?}");

        audio.replace_set_levels(SucroseLevels::default());
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while page.mutes().len() < 2 && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(page.mutes(), [true, false]);
        assert_eq!(page.volumes(), [80, 30, 0, 100]);
        audio.stop();
    }

    #[test]
    fn a_controller_without_a_set_takes_no_levels_from_a_new_theme() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, None);

        audio.replace_set_levels(SucroseLevels {
            volume: 30.0,
            muted: true,
        });
        settle();

        assert!(!audio.has_set());
        assert!(page.mutes().is_empty(), "{:?}", page.mutes());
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
        let before = recorder.calls();
        assert!(before.iter().all(|call| *call == (4242, 1.0, false)), "{before:?}");
        settle();
        assert_eq!(recorder.calls(), before, "a follower's sessions are not touched");

        audio.set_follower(false);
        assert_eq!(page.mutes(), [true, false]);
        assert_eq!(page.volumes(), [0, 100]);
        let calls = wait_for(&recorder, |calls| calls.len() > before.len());
        assert_eq!(
            calls.last(),
            Some(&(4242, 1.0, false)),
            "the promoted master's sessions get full volume"
        );
        audio.stop();
    }

    #[test]
    fn a_generated_page_keeps_its_own_volume_and_gets_the_global_volume_and_the_mute_rules() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller_for(&recorder, &page, 100, None, VolumeAt::GeneratedPage);

        audio.set_global(60);
        audio.set_follower(true);
        audio.set_follower(false);
        audio.set_global(0);
        settle();

        let calls = recorder.calls();
        assert!(
            !calls.is_empty() && calls.iter().all(|call| *call == (4242, 1.0, false)),
            "the page applies the volume, the sessions are only kept at full volume: {calls:?}"
        );
        assert_eq!(page.volumes(), [60, 0], "the engine gets the global volume, as before");
        assert_eq!(page.mutes(), [true, false, true]);
        audio.stop();
    }

    #[test]
    fn a_page_script_keeps_the_sessions_at_full_level_and_the_mute_rules() {
        // The page script applies the level; the sessions of the shared WebView2 Runtime executable only have to be at full level.
        for global in [100, 30] {
            assert_eq!(
                audio_state(global, levels(50.0, false), false, VolumeAt::PageScript),
                state(Some(1.0), false)
            );
        }
        assert_eq!(
            audio_state(0, None, false, VolumeAt::PageScript),
            state(None, true),
            "the page is muted at 0"
        );
        assert_eq!(
            audio_state(100, None, true, VolumeAt::PageScript),
            state(None, true),
            "a follower is muted"
        );
        assert_eq!(
            audio_state(100, levels(100.0, true), false, VolumeAt::PageScript),
            state(None, true),
            "a muted set is muted"
        );
        assert_eq!(
            audio_state(100, levels(0.0, false), false, VolumeAt::PageScript),
            state(None, true),
            "a set volume of 0 is muted"
        );
    }

    #[test]
    fn the_page_script_keeps_the_sessions_at_full_level_and_tells_the_engine_the_heard_volume() {
        let volume = |global, set, follower| {
            engine_volume(
                global,
                set,
                audio_state(global, set, follower, VolumeAt::PageScript),
                VolumeAt::PageScript,
            )
        };
        assert_eq!(
            volume(100, None, false),
            100,
            "the factor is 1 at 100: the media are not touched"
        );
        assert_eq!(volume(30, None, false), 30);
        assert_eq!(
            volume(80, levels(50.0, false), false),
            40,
            "the global volume times the set's"
        );
        assert_eq!(volume(0, None, false), 0);
        assert_eq!(
            volume(80, None, true),
            0,
            "a follower has the factor 0 as well as the page mute"
        );
        assert_eq!(volume(80, levels(50.0, true), false), 0);

        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller_for(&recorder, &page, 100, None, VolumeAt::PageScript);
        audio.set_global(30);
        audio.set_follower(true);
        audio.set_follower(false);
        audio.set_global(100);
        settle();

        let calls = recorder.calls();
        assert!(
            !calls.is_empty() && calls.iter().all(|call| *call == (4242, 1.0, false)),
            "no session is ever set below full level: {calls:?}"
        );
        assert_eq!(
            page.volumes(),
            [30, 0, 30, 100],
            "the engine is told the volume the user hears"
        );
        assert_eq!(page.mutes(), [true, false]);
        audio.stop();
        assert!(recorder.calls().iter().all(|call| *call == (4242, 1.0, false)));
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

    /// Collects the messages logged on the capturing thread.
    struct Messages(Arc<Mutex<Vec<String>>>);

    impl tracing::Subscriber for Messages {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }

        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }

        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

        fn event(&self, event: &tracing::Event<'_>) {
            event.record(&mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                if field.name() == "message" {
                    self.0
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(format!("{value:?}"));
                }
            });
        }

        fn enter(&self, _: &tracing::span::Id) {}

        fn exit(&self, _: &tracing::span::Id) {}
    }

    #[test]
    fn without_session_volumes_a_page_that_applies_its_level_starts_no_worker() {
        for (at, volumes) in [
            // A theme page's script takes the level the user hears: the global volume times the set's.
            (VolumeAt::PageScript, &[50, 15, 0][..]),
            // A generated page applies the set's volume itself and is told the global one.
            (VolumeAt::GeneratedPage, &[30][..]),
        ] {
            let recorder = Recorder::new(0, true);
            let page = Arc::new(Page::default());
            let lines = Arc::new(Mutex::new(Vec::new()));

            let started = crate::test_log::with_subscriber(Messages(Arc::clone(&lines)), || {
                let audio = controller_for(&recorder, &page, 100, levels(50.0, false), at);
                audio.set_global(30);
                audio.set_follower(true);
                settle();
                let started = audio.worker.lock().unwrap_or_else(PoisonError::into_inner).is_some();
                audio.stop();
                started
            });

            assert!(!started, "{at:?}: no level worker");
            assert!(recorder.calls().is_empty(), "{at:?}: {:?}", recorder.calls());
            assert_eq!(page.volumes(), volumes, "{at:?}: the page still gets its level");
            assert_eq!(page.mutes(), [true], "{at:?}: and its mute");
            let lines = lines.lock().unwrap_or_else(PoisonError::into_inner);
            assert!(
                !lines.iter().any(|line| line.contains("volume of web pages")),
                "{at:?}: {lines:?}"
            );
        }

        // The players' controller (mpv) keeps no session either.
        let recorder = Recorder::new(0, true);
        let audio = AudioController::for_player(Arc::clone(&recorder) as Arc<dyn Platform>, 4242, PERIOD);
        audio.set_follower(false);
        settle();
        assert!(recorder.calls().is_empty(), "{:?}", recorder.calls());
        assert!(audio.worker.lock().unwrap_or_else(PoisonError::into_inner).is_none());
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
    fn a_players_set_calls_its_mute_mute_and_hands_everything_else_to_the_engine() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller_for(
            &recorder,
            &page,
            100,
            Some(SucroseLevels::default()),
            VolumeAt::Sessions,
        )
        .with_engine_set();
        let web = controller(&recorder, &page, 100, Some(SucroseLevels::default()));

        assert!(audio.engine_set() && !web.engine_set());
        assert!(audio.apply_change("mute", r#"{"type":"checkbox","value":true}"#));
        assert!(
            !web.apply_change("mute", r#"{"type":"checkbox","value":true}"#),
            "the Sucrose set says muted"
        );
        assert!(!audio.apply_change("brightness", r#"{"type":"slider","value":20}"#));
        assert_eq!(page.mutes(), [true], "mute silences the page, never a session");
        assert!(audio.apply_change("volume", r#"{"type":"slider","value":30}"#));
        settle();
        assert!(recorder.calls().iter().all(|call| !call.2), "a session is never muted");
        audio.stop();
        web.stop();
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
        assert!(recorder.calls().iter().all(|call| *call == (4242, 1.0, false)));
    }

    #[test]
    fn the_wait_for_a_session_starts_short_and_doubles_up_to_the_period_or_the_full_volume_cap() {
        let period = Duration::from_secs(2);
        let waits = |full: bool| {
            let mut wait = None;
            let mut waits = Vec::new();
            for _ in 0..12 {
                let next = retry_wait(wait, period, full);
                waits.push(next.as_millis());
                wait = Some(next);
            }
            waits
        };
        assert_eq!(
            waits(true),
            [
                250, 500, 1000, 2000, 4000, 8000, 16000, 32000, 64000, 64000, 64000, 64000
            ]
        );
        assert_eq!(
            waits(false),
            [250, 500, 1000, 2000, 2000, 2000, 2000, 2000, 2000, 2000, 2000, 2000]
        );
        assert_eq!(
            retry_wait(Some(Duration::ZERO), period, true),
            Duration::from_millis(250),
            "never shorter than the first wait"
        );
    }

    #[test]
    fn a_players_controller_keeps_its_sessions_at_full_volume_only_while_it_plays_the_sound() {
        let recorder = Recorder::new(1, false);
        let audio = AudioController::for_player(Arc::clone(&recorder) as Arc<dyn Platform>, 4242, PERIOD);
        assert!(!audio.controls_engine() && !audio.has_set());
        settle();
        assert!(
            recorder.calls().is_empty(),
            "a renderer starts as a follower and plays no sound"
        );

        audio.set_follower(false);
        wait_for(&recorder, |calls| !calls.is_empty());
        settle();
        assert_eq!(
            recorder.calls(),
            [(4242, 1.0, false)],
            "the master's session gets full volume once, whatever Windows kept for the executable"
        );

        audio.set_follower(true);
        audio.set_follower(false);
        let calls = wait_for(&recorder, |calls| calls.len() >= 2);
        assert_eq!(
            calls,
            [(4242, 1.0, false), (4242, 1.0, false)],
            "a promotion sets it again"
        );
        audio.stop();
        assert_eq!(recorder.calls(), calls, "nothing to give back at full volume");
    }

    #[test]
    fn a_players_controller_without_a_session_keeps_trying_and_a_web_controller_drives_its_engine() {
        let recorder = Recorder::new(0, false);
        let audio = AudioController::for_player(Arc::clone(&recorder) as Arc<dyn Platform>, 4242, PERIOD);
        audio.set_follower(false);

        let calls = wait_for(&recorder, |calls| calls.len() >= 3);

        assert!(
            calls.len() >= 3,
            "a video whose sound has not started yet is tried again: {calls:?}"
        );
        audio.stop();
        let page = Arc::new(Page::default());
        assert!(controller(&Recorder::new(1, false), &page, 100, None).controls_engine());
    }
    #[test]
    fn an_applications_level_is_the_global_volume_for_the_master_and_zero_for_every_silence() {
        assert!((application_level(40, false, false) - 0.4).abs() < f32::EPSILON);
        assert!((application_level(100, false, false) - 1.0).abs() < f32::EPSILON);
        assert!(
            (application_level(250, false, false) - 1.0).abs() < f32::EPSILON,
            "a volume above 100 counts as 100"
        );
        assert_eq!(
            application_level(40, true, false),
            0.0,
            "a follower of a Duplicate group"
        );
        assert_eq!(
            application_level(0, false, false),
            0.0,
            "the sound rules and a volume of 0"
        );
        assert_eq!(application_level(40, false, true), 0.0, "a paused wallpaper");
        for level in [application_level(0, true, true), application_level(255, false, false)] {
            assert!(!level.is_nan() && (0.0..=1.0).contains(&level), "{level}");
        }
    }

    #[test]
    fn an_applications_controller_sets_its_sessions_to_a_level_in_every_state_and_never_mutes() {
        let recorder = Recorder::new(1, false);
        let audio = AudioController::for_application(Arc::clone(&recorder) as Arc<dyn Platform>, 4242, PERIOD, 40);
        assert!(audio.controls_engine() && !audio.has_set());
        let calls = wait_for(&recorder, |calls| !calls.is_empty());
        assert_eq!(
            calls[0],
            (4242, 0.0, false),
            "it starts as a follower: level 0, never a mute"
        );

        audio.set_follower(false);
        let calls = wait_for(&recorder, |calls| calls.last().is_some_and(|call| call.1 > 0.39));
        assert_eq!(
            calls.last(),
            Some(&(4242, 0.4, false)),
            "the master plays at the global volume"
        );

        audio.set_global(0);
        let calls = wait_for(&recorder, |calls| calls.last().is_some_and(|call| call.1 == 0.0));
        assert_eq!(
            calls.last(),
            Some(&(4242, 0.0, false)),
            "a silence of the sound rules is level 0"
        );
        audio.set_global(40);
        wait_for(&recorder, |calls| calls.last().is_some_and(|call| call.1 > 0.39));

        audio.set_paused(true);
        let calls = wait_for(&recorder, |calls| calls.last().is_some_and(|call| call.1 == 0.0));
        assert_eq!(
            calls.last(),
            Some(&(4242, 0.0, false)),
            "a paused program is silent and keeps running"
        );
        audio.set_paused(false);
        let calls = wait_for(&recorder, |calls| calls.last().is_some_and(|call| call.1 > 0.39));
        assert_eq!(
            calls.last(),
            Some(&(4242, 0.4, false)),
            "the resume gives the sound back"
        );

        audio.stop();
        let calls = recorder.calls();
        assert_eq!(
            calls.last(),
            Some(&(4242, 1.0, false)),
            "a normal stop restores full level"
        );
        assert!(calls.iter().all(|call| !call.2), "no session is ever muted: {calls:?}");
    }

    #[test]
    fn an_applications_controller_without_a_session_is_left_alone_and_keeps_trying() {
        let recorder = Recorder::new(0, false);
        let audio = AudioController::for_application(Arc::clone(&recorder) as Arc<dyn Platform>, 4242, PERIOD, 100);
        audio.set_follower(false);

        let calls = wait_for(&recorder, |calls| calls.len() >= 3);

        assert!(
            calls.len() >= 3,
            "a program that opens its sound later is tried again: {calls:?}"
        );
        audio.stop();
    }

    #[test]
    fn only_an_applications_controller_acts_on_a_pause() {
        let recorder = Recorder::new(1, false);
        let page = Arc::new(Page::default());
        let audio = controller(&recorder, &page, 100, None);
        wait_for(&recorder, |calls| !calls.is_empty());
        let before = recorder.calls();

        audio.set_paused(true);
        settle();

        assert_eq!(recorder.calls(), before, "a web page pauses itself");
        audio.stop();
    }

    #[test]
    fn a_program_under_a_renderer_is_part_of_the_service_tree_and_never_another_applications_sound() {
        use sucrose_platform::audio::{SessionReading, descendants, plays_for_another};
        // The service 10 started the renderer 20, which started the program 30, which started a helper 31.
        let tree = descendants(10, &[(20, 10), (30, 20), (31, 30), (99, 1)]);
        assert_eq!(tree, [10, 20, 30, 31]);
        let playing = |process| SessionReading {
            process,
            system_sounds: false,
            active: true,
            muted: false,
            volume: 1.0,
        };

        assert!(
            !plays_for_another(&[playing(30), playing(31)], &tree),
            "its own sessions do not silence it"
        );
        assert!(
            plays_for_another(&[playing(30), playing(99)], &tree),
            "another program's sound still does"
        );
    }
}
