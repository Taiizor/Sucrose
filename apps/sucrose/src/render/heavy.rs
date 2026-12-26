//! The two-step Heavy pause (D-044): the engine pauses like Light first, the desktop surface then holds a copy of the
//! picture, and only then does the engine let go of its resources (mpv its decoder and video output, the built-in GIF
//! renderer its decoder thread). When no picture can be captured the engine stays at Light, so the desktop never turns
//! black. On macOS the capture waits until mpv has drawn the first frame of its file ([`waits_for_drawing`]). After a
//! resume the held frame stays until the engine shows its own picture again: at least a second, and for an engine with a
//! clock (mpv, which loads the file again) until its first frame after the resume. An engine that shows its window again
//! before it has painted into it (CEF) gets the held frame above its windows from the hold on, and after the second the
//! frame waits until the engine says it produces frames again. On macOS the held frame is above what any engine draws, in
//! the surface's own window. The wait has a limit ([`release_limit`]).
//!
//! Two threads take part. The IPC reader carries out the service's pause commands through [`Heavy::set_paused`]; the
//! thread that owns the surface (the only one that may capture it) runs [`Step`] from its message loop and arms its
//! timers there. The Heavy call itself runs on a short-lived thread of its own, because releasing an engine can wait
//! on the surface thread's messages.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use sucrose_engine::{Engine, EngineError, PauseLevel};
use sucrose_platform::{DesktopSurface, LoopProxy, LoopTimers};

/// The loop timer that waits for the Light pause to settle before the frame is captured.
pub const HOLD_TIMER: u32 = 100;
/// The loop timer that lets go of the held frame after a resume.
pub const RELEASE_TIMER: u32 = 101;
/// How long the surface waits after the Light step before it captures the picture.
const HOLD_DELAY_MS: u32 = 300;
/// How often macOS looks at the surface's picture before a Heavy pause gives up on a black one, [`HOLD_DELAY_MS`] apart.
const HOLD_LOOKS: u32 = 3;
/// How long a Heavy pause on macOS waits at most for an engine to draw; then it looks at what the surface shows.
const DRAW_LIMIT: Duration = Duration::from_secs(30);
/// How long the held frame stays at least after a resume: an engine without a clock has restored its own picture by then.
const RELEASE_DELAY_MS: u32 = 1000;
/// How often the surface looks again, after [`RELEASE_DELAY_MS`], whether the engine shows its own picture.
const RELEASE_POLL_MS: u32 = 50;

/// How long the held frame waits at most for the engine's picture after a resume; then it goes anyway. Wide: an mpv reload
/// of a 4K clip took up to 4.7 s (D-044). Short only for a page on macOS, that is for an engine without a clock: it draws
/// nothing while its window cannot be seen (D-087), so its answer may not come at all, and a person who then uncovers the
/// wallpaper must not look at an old picture for long.
const fn release_limit(macos: bool, has_clock: bool) -> Duration {
    Duration::from_secs(if macos && !has_clock { 3 } else { 30 })
}

/// What the IPC thread asks of the surface thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Request {
    /// A Heavy pause carried out its Light step: hold the picture. The number is the pause it belongs to.
    Hold(u64),
    /// The wallpaper was resumed.
    Resumed,
}

/// What the IPC thread and the surface thread share about Heavy pauses.
#[derive(Debug, Default)]
pub struct Heavy {
    /// The newest request for the surface thread.
    request: Mutex<Option<Request>>,
    /// Whether the wallpaper reported its first frame (there is no picture to hold before that).
    first_frame: AtomicBool,
    /// The number of the latest pause or resume. Every call into the engine's pause state holds this lock, so a resume
    /// that arrives while the Heavy step runs waits for it, and a Heavy step that arrives after a resume is dropped.
    gate: Mutex<u64>,
}

impl Heavy {
    /// Carries out a pause or resume of the service at `level`. A pause at Heavy does the Light step now and asks the
    /// surface thread (woken through `proxy`) to hold the picture before the engine lets go.
    ///
    /// # Errors
    /// When the engine refuses the Light pause or the resume.
    pub fn set_paused(
        &self,
        engine: &dyn Engine,
        paused: bool,
        level: PauseLevel,
        proxy: &LoopProxy,
    ) -> Result<(), EngineError> {
        let mut gate = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        *gate += 1;
        let epoch = *gate;
        if !paused {
            engine.set_paused(false, level)?;
            drop(gate);
            self.ask(Request::Resumed, proxy);
            return Ok(());
        }
        engine.set_paused(true, PauseLevel::Light)?;
        drop(gate);
        if level == PauseLevel::Heavy {
            self.ask(Request::Hold(epoch), proxy);
        }
        Ok(())
    }

    /// The wallpaper showed its first frame; a pending Heavy pause can capture it now.
    pub fn first_frame_shown(&self, proxy: &LoopProxy) {
        if !self.first_frame.swap(true, Ordering::SeqCst) {
            proxy.wake();
        }
    }

    fn ask(&self, request: Request, proxy: &LoopProxy) {
        *self.request.lock().unwrap_or_else(PoisonError::into_inner) = Some(request);
        proxy.wake();
    }
}

/// Where the surface thread is in a Heavy pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    /// A Heavy pause was asked for, the first frame is not there yet.
    WaitingFrame,
    /// The capture timer runs.
    Armed,
    /// The frame is held and the engine was asked to let go.
    Held,
    /// A resume happened and the held frame goes when its timer fires.
    Releasing,
}

/// The surface thread's part of the Heavy pause, driven by its message loop.
#[derive(Debug)]
pub struct Step {
    phase: Phase,
    epoch: u64,
    /// When the capture timer was first set for this pause.
    armed: Instant,
    /// How often the capture of this pause was black.
    black_looks: u32,
    /// When the latest resume of a held frame came in.
    resumed: Instant,
}

impl Default for Step {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            epoch: 0,
            armed: Instant::now(),
            black_looks: 0,
            resumed: Instant::now(),
        }
    }
}

impl Step {
    /// The loop was woken: look at what the IPC thread asked for.
    pub fn on_wake(&mut self, heavy: &Arc<Heavy>, engine: &Arc<dyn Engine>, timers: LoopTimers) {
        let request = heavy.request.lock().unwrap_or_else(PoisonError::into_inner).take();
        match request {
            Some(Request::Hold(epoch)) => match self.phase {
                // The picture is held already: nothing to capture again (a capture would see the engine's empty window).
                Phase::Held => self.epoch = epoch,
                Phase::Releasing => {
                    timers.kill(RELEASE_TIMER);
                    self.epoch = epoch;
                    self.phase = Phase::Held;
                    release_engine(heavy, engine, epoch, None);
                }
                Phase::Idle | Phase::WaitingFrame | Phase::Armed => {
                    timers.kill(HOLD_TIMER);
                    self.epoch = epoch;
                    self.black_looks = 0;
                    self.phase = Phase::WaitingFrame;
                }
            },
            Some(Request::Resumed) => match self.phase {
                Phase::Held | Phase::Releasing => {
                    self.phase = Phase::Releasing;
                    self.resumed = Instant::now();
                    timers.set(RELEASE_TIMER, RELEASE_DELAY_MS);
                }
                Phase::Idle | Phase::WaitingFrame | Phase::Armed => {
                    timers.kill(HOLD_TIMER);
                    self.phase = Phase::Idle;
                }
            },
            None => {}
        }
        if self.phase == Phase::WaitingFrame && heavy.first_frame.load(Ordering::SeqCst) {
            self.phase = Phase::Armed;
            self.armed = Instant::now();
            timers.set(HOLD_TIMER, HOLD_DELAY_MS);
        }
    }

    /// A loop timer fired. `true` when it was one of this step's.
    pub fn on_timer(
        &mut self,
        id: u32,
        heavy: &Arc<Heavy>,
        engine: &Arc<dyn Engine>,
        surface: &DesktopSurface,
        timers: LoopTimers,
    ) -> bool {
        match id {
            HOLD_TIMER => {
                timers.kill(HOLD_TIMER);
                if self.phase != Phase::Armed {
                    return true;
                }
                if waits_for_drawing(cfg!(target_os = "macos"), engine.as_ref(), self.armed.elapsed()) {
                    tracing::debug!(engine = engine.name(), "nothing drawn yet, the capture waits");
                    timers.set(HOLD_TIMER, HOLD_DELAY_MS);
                    return true;
                }
                let (fraction, captured) = match surface.hold_frame() {
                    Ok(fraction) => (fraction, true),
                    Err(error) => {
                        tracing::warn!(%error, "the picture of the desktop surface cannot be captured");
                        (0.0, false)
                    }
                };
                if surface.holds_frame() {
                    self.phase = Phase::Held;
                    // Before the engine lets go: its windows may show again before its picture does on the resume.
                    if held_above(engine.as_ref()) {
                        if surface.raise_held_frame() {
                            tracing::info!(engine = engine.name(), "held frame above the engine");
                        } else {
                            tracing::warn!(
                                engine = engine.name(),
                                "the held frame stays below the engine's windows, the resume can show black for a moment"
                            );
                        }
                    }
                    release_engine(heavy, engine, self.epoch, Some(fraction));
                } else if captured && looks_again(cfg!(target_os = "macos"), self.black_looks) {
                    self.black_looks += 1;
                    tracing::info!(
                        engine = engine.name(),
                        frame = fraction,
                        "the captured picture is black, looking again"
                    );
                    timers.set(HOLD_TIMER, HOLD_DELAY_MS);
                } else {
                    // The accepted reduction of D-22 for this wallpaper: the engine keeps its picture at Light.
                    tracing::info!(
                        engine = engine.name(),
                        frame = fraction,
                        "heavy pause keeps the picture: no frame captured"
                    );
                    self.phase = Phase::Idle;
                }
                true
            }
            RELEASE_TIMER => {
                timers.kill(RELEASE_TIMER);
                if self.phase != Phase::Releasing {
                    return true;
                }
                let waited = self.resumed.elapsed();
                let limit = release_limit(cfg!(target_os = "macos"), engine.clock().is_some());
                match release_step(shows_picture(engine.as_ref()), waited, limit) {
                    Release::Wait => {
                        timers.set(RELEASE_TIMER, RELEASE_POLL_MS);
                        return true;
                    }
                    Release::Now => {}
                    Release::GiveUp => tracing::warn!(
                        engine = engine.name(),
                        "the engine shows no picture after the resume, the held frame goes anyway"
                    ),
                }
                surface.release_frame();
                tracing::info!(
                    engine = engine.name(),
                    after_ms = u64::try_from(waited.as_millis()).unwrap_or(u64::MAX),
                    "held frame released"
                );
                self.phase = Phase::Idle;
                true
            }
            _ => false,
        }
    }
}

/// Whether the capture of a Heavy pause waits, `waited` after its timer was first set, because `engine` has drawn nothing of
/// its file yet. mpv on macOS says that playback started before its render thread has drawn, on a hosted Mac more than a
/// second before; the three looks of [`looks_again`] were over by then, and the engine kept its decoder for the whole pause.
/// Only an engine with a clock is asked: a page answers no there for as long as it is covered. Windows never waits.
fn waits_for_drawing(macos: bool, engine: &dyn Engine, waited: Duration) -> bool {
    macos && engine.clock().is_some() && !engine.shows_resumed_picture() && waited < DRAW_LIMIT
}

/// Whether a black capture is tried again after `black_looks` earlier ones. On macOS the window server once handed out an
/// empty picture of a window that showed one (the built-in player on macos-26-intel, run 51901469026; no other run of the
/// round did). A wallpaper that really is black gives up a little later. Windows keeps its single look.
fn looks_again(macos: bool, black_looks: u32) -> bool {
    macos && black_looks + 1 < HOLD_LOOKS
}

/// What a check after a resume does with the held frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Release {
    /// The engine shows its own picture again: the frame goes.
    Now,
    /// The engine shows no picture yet: the frame stays until the next check.
    Wait,
    /// The engine showed no picture within the limit: the frame goes anyway.
    GiveUp,
}

/// The check `waited` after a resume, with `picture` saying whether the engine shows its own picture again; the frame
/// waits for it no longer than `limit`.
fn release_step(picture: bool, waited: Duration, limit: Duration) -> Release {
    if picture {
        Release::Now
    } else if waited >= limit {
        Release::GiveUp
    } else {
        Release::Wait
    }
}

/// Whether `engine` shows its own picture. An engine with the held frame above its windows says so itself
/// ([`Engine::shows_resumed_picture`]): CEF once Chromium produces frames for the page again after the resume. A
/// capture of its window cannot tell, because the capture of a child window holds what the windows above it show, the
/// held frame included. An engine with a clock does once the first frame of what it plays is shown: mpv loads the file a
/// Heavy pause released again, and its clock starts with that file's first frame. On macOS mpv also says whether that
/// frame is drawn, which can take a while longer there. Any other engine restores its picture in place, by the first check.
fn shows_picture(engine: &dyn Engine) -> bool {
    let started = held_above(engine) || engine.clock().is_none_or(|clock| clock.has_started());
    started && engine.shows_resumed_picture()
}

/// Whether the held frame of `engine` is shown above its windows ([`Engine::held_frame_above`]).
fn held_above(engine: &dyn Engine) -> bool {
    engine.held_frame_above()
}

/// Asks the engine for the Heavy step of the pause `epoch`, on a thread of its own. A resume that came in between
/// changed the epoch, and the step is dropped.
fn release_engine(heavy: &Arc<Heavy>, engine: &Arc<dyn Engine>, epoch: u64, fraction: Option<f32>) {
    let heavy = Arc::clone(heavy);
    let engine = Arc::clone(engine);
    let spawned = thread::Builder::new().name("heavy-pause".to_owned()).spawn(move || {
        let gate = heavy.gate.lock().unwrap_or_else(PoisonError::into_inner);
        if *gate != epoch {
            tracing::debug!("the wallpaper was resumed before its Heavy pause, nothing to release");
            return;
        }
        match engine.set_paused(true, PauseLevel::Heavy) {
            Ok(()) => match fraction {
                Some(frame) => tracing::info!(engine = engine.name(), frame, "heavy pause"),
                None => tracing::info!(engine = engine.name(), "heavy pause"),
            },
            Err(error) => tracing::warn!(%error, engine = engine.name(), "the engine cannot release its resources"),
        }
        drop(gate);
    });
    if let Err(error) = spawned {
        tracing::warn!(%error, "cannot start the Heavy pause thread, the engine stays at Light");
    }
}

#[cfg(test)]
mod tests {
    use sucrose_core::settings::Stretch;
    use sucrose_engine::EngineClock;
    use sucrose_ipc::protocol::PlaybackSettings;

    use super::*;

    /// An engine for the release checks: with a clock whose first frame is shown or not (`started`), or without one, and
    /// with the held frame above its windows or not (`above`). `drawn` is what one without the frame above answers for
    /// its picture: only mpv on macOS ever says no.
    struct Fake {
        clock: bool,
        started: AtomicBool,
        above: bool,
        drawn: AtomicBool,
    }

    impl Fake {
        fn with_clock(started: bool) -> Self {
            Self {
                clock: true,
                started: AtomicBool::new(started),
                above: false,
                drawn: AtomicBool::new(true),
            }
        }

        fn without_clock() -> Self {
            Self {
                clock: false,
                started: AtomicBool::new(false),
                above: false,
                drawn: AtomicBool::new(true),
            }
        }

        fn with_frame_above() -> Self {
            Self {
                above: true,
                ..Self::without_clock()
            }
        }
    }

    impl Engine for Fake {
        fn name(&self) -> &'static str {
            "fake"
        }

        fn set_paused(&self, _paused: bool, _level: PauseLevel) -> Result<(), EngineError> {
            Ok(())
        }

        fn set_volume(&self, _volume: u8) -> Result<(), EngineError> {
            Ok(())
        }

        fn set_loop(&self, _looping: bool) -> Result<(), EngineError> {
            Ok(())
        }

        fn set_stretch(&self, _stretch: Stretch) -> Result<(), EngineError> {
            Ok(())
        }

        fn load_source(&self, _source: &std::path::Path, _settings: &PlaybackSettings) -> Result<(), EngineError> {
            Ok(())
        }

        fn clock(&self) -> Option<&dyn EngineClock> {
            if self.clock { Some(self) } else { None }
        }

        fn held_frame_above(&self) -> bool {
            self.above
        }

        fn shows_resumed_picture(&self) -> bool {
            if self.above { &self.started } else { &self.drawn }.load(Ordering::SeqCst)
        }
    }

    impl EngineClock for Fake {
        fn position_s(&self) -> Option<f64> {
            None
        }

        fn duration_s(&self) -> Option<f64> {
            None
        }

        fn frame_period(&self) -> (f64, bool) {
            (0.04, false)
        }

        fn speed(&self) -> f64 {
            1.0
        }

        fn set_speed(&self, _speed: f64) -> Result<(), EngineError> {
            Ok(())
        }

        fn seek_exact(&self, _position_s: f64) -> Result<(), EngineError> {
            Ok(())
        }

        fn is_paused(&self) -> bool {
            false
        }

        fn has_started(&self) -> bool {
            self.started.load(Ordering::SeqCst)
        }

        fn start_failure(&self) -> Option<String> {
            None
        }

        fn loop_gen(&self) -> u32 {
            0
        }

        fn wait_event(&self, _timeout: Duration) -> bool {
            false
        }
    }

    #[test]
    fn an_engine_with_a_clock_shows_its_picture_only_once_its_first_frame_is_shown() {
        // mpv while its Heavy resume reloads the file, then once the reload's first frame is shown.
        let engine = Fake::with_clock(false);
        assert!(!shows_picture(&engine));
        engine.started.store(true, Ordering::SeqCst);
        assert!(shows_picture(&engine));
    }

    #[test]
    fn an_engine_whose_clock_starts_before_it_draws_shows_its_picture_once_it_has_drawn() {
        // mpv on macOS: playback starts, and its render thread draws the first frame of the file up to 2 s later.
        let engine = Fake::with_clock(true);
        engine.drawn.store(false, Ordering::SeqCst);
        assert!(!shows_picture(&engine));
        engine.drawn.store(true, Ordering::SeqCst);
        assert!(shows_picture(&engine));
    }

    #[test]
    fn an_engine_without_a_clock_shows_its_picture_at_once() {
        // The built-in GIF renderer and WebView2 restore their picture in place.
        assert!(shows_picture(&Fake::without_clock()));
    }

    #[test]
    fn an_engine_with_the_frame_above_shows_its_picture_once_it_says_so() {
        // CEF after a resume: its window is shown at once and black until Chromium's first frame.
        let engine = Fake::with_frame_above();
        assert!(!shows_picture(&engine));
        engine.started.store(true, Ordering::SeqCst);
        assert!(shows_picture(&engine));
    }

    #[test]
    fn the_held_frame_waits_for_the_picture_and_goes_with_it() {
        let ms = Duration::from_millis;
        for (macos, has_clock) in [(false, false), (false, true), (true, false), (true, true)] {
            let step = |picture, waited| release_step(picture, waited, release_limit(macos, has_clock));
            assert_eq!(step(false, ms(0)), Release::Wait);
            assert_eq!(step(false, ms(u64::from(RELEASE_DELAY_MS))), Release::Wait);
            assert_eq!(step(true, ms(u64::from(RELEASE_DELAY_MS))), Release::Now);
            assert_eq!(step(true, ms(4_050)), Release::Now);
        }
        // A reload of 2-4 s (04-71 H1: 2.1-2.9 s, a 4K clip on two monitors 4.0 s) keeps the frame, on macOS too.
        for macos in [false, true] {
            assert_eq!(
                release_step(false, ms(4_000), release_limit(macos, true)),
                Release::Wait
            );
        }
    }

    #[test]
    fn the_capture_waits_on_macos_until_an_engine_with_a_clock_has_drawn() {
        let engine = Fake::with_clock(true);
        engine.drawn.store(false, Ordering::SeqCst);
        assert!(waits_for_drawing(true, &engine, Duration::ZERO));
        assert!(waits_for_drawing(true, &engine, Duration::from_secs(8)));
        assert!(!waits_for_drawing(true, &engine, DRAW_LIMIT), "not for ever");
        assert!(!waits_for_drawing(false, &engine, Duration::ZERO), "Windows and Linux");
        engine.drawn.store(true, Ordering::SeqCst);
        assert!(!waits_for_drawing(true, &engine, Duration::ZERO));

        // A page that is covered has not drawn again since its last resume, and may not for as long as it is covered.
        let page = Fake::without_clock();
        page.drawn.store(false, Ordering::SeqCst);
        assert!(!waits_for_drawing(true, &page, Duration::ZERO));
    }

    #[test]
    fn a_black_capture_is_tried_again_on_macos_only_and_not_for_ever() {
        let looks = |macos: bool| 1 + (0..).take_while(|black| looks_again(macos, *black)).count();

        assert_eq!(looks(true), HOLD_LOOKS as usize);
        assert_eq!(looks(false), 1, "the single look of Windows and Linux");
    }

    #[test]
    fn the_held_frame_goes_anyway_after_the_timeout() {
        let one = Duration::from_millis(1);
        for (macos, has_clock, seconds) in [
            (false, false, 30),
            (false, true, 30),
            (true, true, 30),
            (true, false, 3),
        ] {
            let limit = Duration::from_secs(seconds);
            let step = |picture, waited| release_step(picture, waited, release_limit(macos, has_clock));
            assert_eq!(step(false, limit - one), Release::Wait);
            assert_eq!(step(false, limit), Release::GiveUp);
            assert_eq!(step(false, limit + one), Release::GiveUp);
            assert_eq!(step(true, limit + one), Release::Now);
        }
    }
}
