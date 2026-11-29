//! The two-step Heavy pause (D-044): the engine pauses like Light first, the desktop surface then holds a copy of the
//! picture, and only then does the engine let go of its resources (mpv its decoder and video output, the built-in GIF
//! renderer its decoder thread). When no picture can be captured the engine stays at Light, so the desktop never turns
//! black.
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
};

use sucrose_engine::{Engine, EngineError, PauseLevel};
use sucrose_platform::{DesktopSurface, LoopProxy, LoopTimers};

/// The loop timer that waits for the Light pause to settle before the frame is captured.
pub const HOLD_TIMER: u32 = 100;
/// The loop timer that lets go of the held frame after a resume.
pub const RELEASE_TIMER: u32 = 101;
/// How long the surface waits after the Light step before it captures the picture.
const HOLD_DELAY_MS: u32 = 300;
/// How long the held frame stays after a resume: the engine has restored its own picture by then.
const RELEASE_DELAY_MS: u32 = 1000;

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
}

impl Default for Step {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            epoch: 0,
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
                    self.phase = Phase::WaitingFrame;
                }
            },
            Some(Request::Resumed) => match self.phase {
                Phase::Held | Phase::Releasing => {
                    self.phase = Phase::Releasing;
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
                let fraction = match surface.hold_frame() {
                    Ok(fraction) => fraction,
                    Err(error) => {
                        tracing::warn!(%error, "the picture of the desktop surface cannot be captured");
                        0.0
                    }
                };
                if surface.holds_frame() {
                    self.phase = Phase::Held;
                    release_engine(heavy, engine, self.epoch, Some(fraction));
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
                if self.phase == Phase::Releasing {
                    surface.release_frame();
                    self.phase = Phase::Idle;
                }
                true
            }
            _ => false,
        }
    }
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
