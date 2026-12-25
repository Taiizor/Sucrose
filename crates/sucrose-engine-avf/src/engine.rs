//! The built-in video player of macOS behind the [`Engine`] trait, in the shape of the built-in GIF renderer.
//! [`AvfEngine`] is the thread-safe handle the IPC and clock threads call: it only queues commands, wakes the surface
//! thread and reads what the player published. The pump owns the player and runs on the surface thread, the process
//! main thread, the only one that may call AVFoundation's player.

use std::{path::Path, sync::Arc, time::Duration};

use crossbeam_channel::{Receiver, Sender, TrySendError, bounded};
use sucrose_core::settings::Stretch;
use sucrose_engine::{
    PauseLevel,
    engine::{Engine, EngineClock, EngineError, Started, SurfaceHooks},
};
use sucrose_ipc::protocol::{Assignment, PlaybackSettings};

use crate::player::{Command, Published, local_path};

/// The engine's name in the log.
pub const NAME: &str = "AVFoundation";

/// The pump's timer id; the timers of the renderer and of the service have others.
pub const AVF_TIMER: u32 = 102;

/// How many commands may wait for the surface thread. A full queue drops the newest command and logs it, so the IPC
/// thread never blocks (T-04-13).
const QUEUE_CAPACITY: usize = 64;

/// Wakes the surface thread after a command was queued.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Starts the built-in video player in the view `wid` of the desktop surface, playing the assignment's file. The calling
/// thread must own the surface.
///
/// # Errors
/// [`EngineError::Unsupported`] off macOS, [`EngineError::Start`] when the source is not a local file or there is no view
/// to play in. A file AVFoundation cannot play is reported later by the engine's clock.
pub fn start(wid: u64, assignment: &Assignment, hooks: SurfaceHooks) -> Result<Started, EngineError> {
    imp::start(wid, assignment, hooks)
}

/// The theme's file as a path the player may open: an absolute local path of an existing file, never an address
/// (T-06-89).
///
/// # Errors
/// When the source is empty, names a scheme, is not absolute or is not a file.
pub fn local_file(source: &str) -> Result<&Path, EngineError> {
    local_path(source).map_err(|reason| EngineError::Start {
        reason: reason.to_owned(),
    })
}

/// The thread-safe handle of the built-in video player.
pub struct AvfEngine {
    commands: Sender<Command>,
    wake: Wake,
    published: Arc<Published>,
}

impl std::fmt::Debug for AvfEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AvfEngine")
            .field("published", &self.published)
            .finish_non_exhaustive()
    }
}

impl AvfEngine {
    /// A handle over `published`, and the commands it queues; `wake` is called after each one.
    #[must_use]
    pub fn new(wake: Wake, published: Arc<Published>) -> (Arc<Self>, Receiver<Command>) {
        let (commands, queued) = bounded(QUEUE_CAPACITY);
        let engine = Arc::new(Self {
            commands,
            wake,
            published,
        });
        (engine, queued)
    }

    /// Queues `command` for the surface thread and wakes it. A full queue drops it and says so.
    fn queue(&self, command: Command) {
        match self.commands.try_send(command) {
            Ok(()) => (self.wake)(),
            Err(TrySendError::Full(command)) => {
                tracing::warn!(?command, "the video command queue is full, the command is dropped");
            }
            Err(TrySendError::Disconnected(command)) => tracing::debug!(?command, "the video pump is gone"),
        }
    }
}

impl Engine for AvfEngine {
    fn name(&self) -> &'static str {
        NAME
    }

    /// Light pauses the player. Heavy, after the surface holds the picture, also lets go of the item and the decoder and
    /// keeps the position; the resume loads the file again there (D-044).
    fn set_paused(&self, paused: bool, level: PauseLevel) -> Result<(), EngineError> {
        self.published.set_paused(paused);
        if paused && level == PauseLevel::Heavy {
            // At once, not when the surface thread gets to it: the held frame must not go before the resumed picture.
            self.published.let_go();
        }
        self.queue(Command::Pause { paused, level });
        Ok(())
    }

    /// The player's own volume.
    fn set_volume(&self, volume: u8) -> Result<(), EngineError> {
        self.queue(Command::Volume(volume));
        Ok(())
    }

    /// The player's own mute: the wallpaper's sound goes, nothing of the system's does.
    fn set_page_mute(&self, muted: bool) -> Result<(), EngineError> {
        self.queue(Command::Mute(muted));
        Ok(())
    }

    fn set_loop(&self, looping: bool) -> Result<(), EngineError> {
        self.queue(Command::Loop(looping));
        Ok(())
    }

    fn set_stretch(&self, stretch: Stretch) -> Result<(), EngineError> {
        self.queue(Command::Stretch(stretch));
        Ok(())
    }

    /// Only the master plays sound (D-02): a follower's player is muted.
    fn set_audio(&self, on: bool) -> Result<(), EngineError> {
        self.queue(Command::Audio(on));
        Ok(())
    }

    /// Plays another verified local file in the same player (D-26): the surface, the layer and the connection stay.
    fn load_source(&self, source: &Path, settings: &PlaybackSettings) -> Result<(), EngineError> {
        let source = source.to_string_lossy();
        let source = local_file(&source)?;
        self.queue(Command::Load(source.to_owned(), *settings));
        Ok(())
    }

    /// The player's layer shows nothing after a Heavy resume until its first frame, so the held frame stays above it.
    fn held_frame_above(&self) -> bool {
        true
    }

    fn shows_resumed_picture(&self) -> bool {
        self.published.has_started()
    }

    fn clock(&self) -> Option<&dyn EngineClock> {
        Some(self)
    }
}

impl EngineClock for AvfEngine {
    /// Read from the item's CoreMedia timebase, so it is exact without asking the main thread (D-030).
    fn position_s(&self) -> Option<f64> {
        self.published.position()
    }

    fn duration_s(&self) -> Option<f64> {
        self.published.duration()
    }

    fn frame_period(&self) -> (f64, bool) {
        self.published.frame_period()
    }

    fn speed(&self) -> f64 {
        self.published.speed()
    }

    fn set_speed(&self, speed: f64) -> Result<(), EngineError> {
        self.published.set_speed(speed);
        self.queue(Command::Speed(speed));
        Ok(())
    }

    fn seek_exact(&self, position_s: f64) -> Result<(), EngineError> {
        self.queue(Command::Seek(position_s));
        Ok(())
    }

    fn is_paused(&self) -> bool {
        self.published.paused()
    }

    fn has_started(&self) -> bool {
        self.published.has_started()
    }

    fn start_failure(&self) -> Option<String> {
        self.published.failure()
    }

    fn loop_gen(&self) -> u32 {
        self.published.loops()
    }

    fn wait_event(&self, timeout: Duration) -> bool {
        self.published.wait(timeout)
    }
}

#[cfg(target_os = "macos")]
pub use imp::AvfPump;

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::*;

    pub(super) fn start(_wid: u64, _assignment: &Assignment, _hooks: SurfaceHooks) -> Result<Started, EngineError> {
        Err(EngineError::Unsupported {
            what: "The built-in video player of macOS".to_owned(),
        })
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use sucrose_engine::engine::SurfacePump;
    use sucrose_platform::LoopTimers;

    use super::*;
    use crate::player::macos::Player;

    pub(super) fn start(wid: u64, assignment: &Assignment, hooks: SurfaceHooks) -> Result<Started, EngineError> {
        let path = local_file(&assignment.source)?;
        let published = Arc::new(Published::default());
        let wake: Wake = {
            let proxy = hooks.proxy.clone();
            Arc::new(move || proxy.wake())
        };
        let player = Player::open(
            wid,
            path,
            &assignment.settings,
            Arc::clone(&published),
            Arc::clone(&wake),
        )?;
        let (engine, queued) = AvfEngine::new(wake, published);
        tracing::info!(
            volume = assignment.settings.volume,
            looping = assignment.settings.looping,
            "avfoundation player started"
        );
        let mut pump = AvfPump {
            commands: queued,
            player,
            timers: hooks.timers,
            armed: None,
        };
        pump.turn(true);
        Ok(Started {
            engine,
            pump: Some(Box::new(pump)),
        })
    }

    /// The surface-thread half of the player.
    pub struct AvfPump {
        commands: Receiver<Command>,
        player: Player,
        timers: LoopTimers,
        /// The interval the timer runs at, `None` while it is stopped.
        armed: Option<u32>,
    }

    impl AvfPump {
        /// Carries out what was queued, lets the player look at its state and arms the timer for the next look. The
        /// commands come first, so no look sees a player that was already told something else. `rearm` starts the timer
        /// also when its interval did not change: a wake is rare, and a loop that ran before may have ended the timer
        /// with it.
        fn turn(&mut self, rearm: bool) {
            while let Ok(command) = self.commands.try_recv() {
                self.player.apply(command);
            }
            let next = self.player.tick();
            if next == self.armed && !rearm {
                return;
            }
            match next {
                Some(ms) => self.timers.set(AVF_TIMER, ms),
                None => self.timers.kill(AVF_TIMER),
            }
            self.armed = next;
        }

        fn end(&mut self) {
            self.timers.kill(AVF_TIMER);
            self.armed = None;
            self.player.close();
        }
    }

    impl SurfacePump for AvfPump {
        fn on_wake(&mut self) {
            self.turn(true);
        }

        fn on_timer(&mut self, id: u32) -> bool {
            if id != AVF_TIMER {
                return false;
            }
            self.turn(false);
            true
        }

        /// The surface gives its view the new frame itself; the layer follows the view.
        fn set_rect(&mut self, _rect: [i32; 4]) {
            self.turn(true);
        }

        fn close(mut self: Box<Self>) {
            self.end();
        }
    }

    impl Drop for AvfPump {
        fn drop(&mut self) {
            self.end();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    #[test]
    fn a_heavy_pause_takes_the_picture_away_before_the_surface_thread_acts() {
        let published = Arc::new(Published::default());
        let (engine, queued) = AvfEngine::new(Arc::new(|| {}), Arc::clone(&published));
        published.first_frame();

        engine.set_paused(true, PauseLevel::Light).expect("queued");
        assert!(engine.shows_resumed_picture() && engine.held_frame_above());
        engine.set_paused(true, PauseLevel::Heavy).expect("queued");
        assert!(!engine.shows_resumed_picture());
        engine.set_paused(false, PauseLevel::Heavy).expect("queued");
        assert!(
            !engine.shows_resumed_picture(),
            "only the player's next first frame counts"
        );
        assert_eq!(queued.try_iter().count(), 3);
    }

    #[test]
    fn a_command_is_queued_with_a_wake_and_the_clock_tells_the_new_state_at_once() {
        let wakes = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&wakes);
        let wake: Wake = Arc::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        });
        let (engine, queued) = AvfEngine::new(wake, Arc::new(Published::default()));
        let clock = engine.clock().expect("a video has a clock");

        clock.set_speed(1.05).expect("queued");
        engine.set_paused(true, PauseLevel::Light).expect("queued");
        assert_eq!(clock.speed(), 1.05);
        assert!(clock.is_paused());
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
        assert_eq!(
            queued.try_iter().collect::<Vec<_>>(),
            [
                Command::Speed(1.05),
                Command::Pause {
                    paused: true,
                    level: PauseLevel::Light
                }
            ]
        );
    }
}
