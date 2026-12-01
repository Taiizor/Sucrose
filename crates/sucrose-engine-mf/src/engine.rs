//! The built-in video player behind the [`Engine`] trait: Media Foundation's media engine in frame-server mode, its frames
//! drawn by Sucrose on a child window of the desktop surface (D-006, D-048). The clock reads come straight from the media
//! engine, which is free-threaded; the surface thread only owns the window and tells the player the surface's new size.

use std::path::Path;

use sucrose_engine::engine::{EngineError, Started};
use sucrose_ipc::protocol::Assignment;

/// The engine's name in the log.
#[cfg(windows)]
const NAME: &str = "MediaFoundation";

/// Starts the built-in video player on the surface window `wid`, playing the assignment's file. The calling thread must
/// own the surface.
///
/// # Errors
/// [`EngineError::Unsupported`] off Windows, [`EngineError::Start`] when the source is not a local file, the window or the
/// media engine cannot be created.
pub fn start(wid: u64, assignment: &Assignment) -> Result<Started, EngineError> {
    imp::start(wid, assignment)
}

/// The theme's file as a path Media Foundation may open: an absolute local path of an existing file, never an address
/// (T-04-163).
///
/// # Errors
/// When the source is empty, names a scheme, is not absolute or is not a file.
pub fn local_file(source: &str) -> Result<&Path, EngineError> {
    let refused = |reason: &str| EngineError::Start {
        reason: reason.to_owned(),
    };
    if source.is_empty() {
        return Err(refused("the video has no file"));
    }
    if source.contains("://") {
        return Err(refused("the built-in video player only plays a local file"));
    }
    let path = Path::new(source);
    if !path.is_absolute() {
        return Err(refused("the video's path is not absolute"));
    }
    if !path.is_file() {
        return Err(refused("the video's file is missing"));
    }
    Ok(path)
}

/// The width and height of the surface rectangle (left, top, right, bottom), never below one pixel.
#[must_use]
pub fn surface_size(rect: [i32; 4]) -> (u32, u32) {
    let side = |low: i32, high: i32| u32::try_from(high.saturating_sub(low).max(1)).unwrap_or(1);
    (side(rect[0], rect[2]), side(rect[1], rect[3]))
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub(super) fn start(_wid: u64, _assignment: &Assignment) -> Result<Started, EngineError> {
        Err(EngineError::Unsupported {
            what: "The built-in video player".to_owned(),
        })
    }
}

#[cfg(windows)]
mod imp {
    use std::{sync::Arc, time::Duration};

    use sucrose_core::settings::Stretch;
    use sucrose_engine::{
        PauseLevel, SurfacePump,
        engine::{Engine, EngineClock},
    };
    use sucrose_ipc::protocol::PlaybackSettings;

    use super::*;
    use crate::player::{PlaybackWindow, Player};

    pub(super) fn start(wid: u64, assignment: &Assignment) -> Result<Started, EngineError> {
        let path = local_file(&assignment.source)?;
        let (width, height) = surface_size(assignment.rect);
        let window = PlaybackWindow::create(wid, width, height)?;
        let player = Player::open(&window, path, &assignment.settings, (width, height))?;
        tracing::info!(
            volume = assignment.settings.volume,
            looping = assignment.settings.looping,
            "media foundation player started"
        );
        let engine = Arc::new(MfEngine { player });
        Ok(Started {
            engine: Arc::clone(&engine) as Arc<dyn Engine>,
            pump: Some(Box::new(WindowPump {
                engine,
                window: Some(window),
            })),
        })
    }

    /// A Media Foundation media engine playing a video.
    pub struct MfEngine {
        player: Player,
    }

    /// The part of the engine the surface thread drives: it owns the window and follows the surface's size.
    struct WindowPump {
        engine: Arc<MfEngine>,
        window: Option<PlaybackWindow>,
    }

    impl WindowPump {
        /// The media engine ends first, then the window it rendered into.
        fn end(&mut self) {
            self.engine.player.shutdown();
            self.window = None;
        }
    }

    impl SurfacePump for WindowPump {
        fn on_wake(&mut self) {}

        fn on_timer(&mut self, _id: u32) -> bool {
            false
        }

        fn set_rect(&mut self, rect: [i32; 4]) {
            let (width, height) = surface_size(rect);
            if let Some(window) = &self.window {
                window.resize(width, height);
                // The swap chain and the video's destination are in pixels of the window, so they follow the new size
                // (DESK-05).
                self.engine.player.set_surface((width, height));
            }
        }

        fn close(mut self: Box<Self>) {
            self.end();
        }
    }

    impl Drop for WindowPump {
        fn drop(&mut self) {
            self.end();
        }
    }

    impl Engine for MfEngine {
        fn name(&self) -> &'static str {
            NAME
        }

        /// Light pauses and plays. Heavy, after the surface holds the picture, remembers the position and shuts the media
        /// engine down, which frees the decoder and the video output; the resume creates it again, seeks and plays (D-044).
        fn set_paused(&self, paused: bool, level: PauseLevel) -> Result<(), EngineError> {
            match (paused, level) {
                (true, PauseLevel::Heavy) => self.player.release(),
                (true, PauseLevel::Light) => self.player.set_paused(true),
                (false, _) => self.player.resume(),
            }
        }

        /// The media engine's own volume is not what the user hears: with it at 30, 100 and 0 the renderer's audio session kept
        /// its level 1.000 and the stream's peak did not change (plan 04-77), so the probe cannot show it works. The
        /// renderer's audio controller carries the wallpaper volume on the session level, as for libVLC (PLAY-02, D-045);
        /// the engine stays at 1.0.
        fn set_volume(&self, _volume: u8) -> Result<(), EngineError> {
            Ok(())
        }

        /// The media engine's own mute, the controller's page mute: a follower, a global volume of 0. The Windows audio
        /// session is never muted (D-045).
        fn set_page_mute(&self, muted: bool) -> Result<(), EngineError> {
            self.player.set_muted(muted)
        }

        fn set_loop(&self, looping: bool) -> Result<(), EngineError> {
            self.player.set_loop(looping)
        }

        fn set_stretch(&self, stretch: Stretch) -> Result<(), EngineError> {
            self.player.set_stretch(stretch)
        }

        /// The master selects the audio stream and a follower deselects it (D-02); the mute is the audio controller's.
        fn set_audio(&self, on: bool) -> Result<(), EngineError> {
            self.player.set_audio(on);
            Ok(())
        }

        /// Plays another verified local file in the same media engine (D-26): the surface, the window and the connection stay.
        fn load_source(&self, source: &Path, settings: &PlaybackSettings) -> Result<(), EngineError> {
            let text = source.to_string_lossy();
            let source = local_file(&text)?;
            self.player.load(source, settings)
        }

        /// After a Heavy pause the player's window shows nothing new until Sucrose presented the first frame of the resumed
        /// video, so the held frame stays above it (as CEF's does) and goes when that frame is on screen.
        fn held_frame_above(&self) -> bool {
            true
        }

        fn shows_resumed_picture(&self) -> bool {
            self.player.events().has_started()
        }

        fn clock(&self) -> Option<&dyn EngineClock> {
            Some(self)
        }
    }

    impl EngineClock for MfEngine {
        fn position_s(&self) -> Option<f64> {
            if self.player.events().has_started() {
                self.player.position_s()
            } else {
                None
            }
        }

        fn duration_s(&self) -> Option<f64> {
            self.player.duration_s()
        }

        /// The video stream's frame rate once Media Foundation reported it, else 30 frames a second as an estimate.
        fn frame_period(&self) -> (f64, bool) {
            self.player.frame_period()
        }

        fn speed(&self) -> f64 {
            self.player.speed()
        }

        fn set_speed(&self, speed: f64) -> Result<(), EngineError> {
            self.player.set_speed(speed)
        }

        fn seek_exact(&self, position_s: f64) -> Result<(), EngineError> {
            self.player.seek(position_s)
        }

        fn is_paused(&self) -> bool {
            self.player.is_paused()
        }

        fn has_started(&self) -> bool {
            self.player.events().has_started()
        }

        fn start_failure(&self) -> Option<String> {
            self.player.events().failure()
        }

        /// How many times the media ended or, looping, wrapped to its start: Media Foundation wraps by itself without an
        /// event, so wraps are counted from the sampled position (D-030).
        fn loop_gen(&self) -> u32 {
            self.player.events().ended().saturating_add(self.player.wraps())
        }

        fn wait_event(&self, timeout: Duration) -> bool {
            let arrived = self.player.events().wait(timeout);
            self.player.settle();
            arrived
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_local_absolute_file_reaches_media_foundation() {
        for source in ["", "https://example.com/a.mp4", "file:///C:/a.mp4", "relative/a.mp4"] {
            let error = local_file(source).expect_err(source);

            assert!(matches!(error, EngineError::Start { .. }), "{source}: {error:?}");
        }
        let missing = local_file(if cfg!(windows) {
            "C:/no/such/a.mp4"
        } else {
            "/no/such/a.mp4"
        })
        .expect_err("a missing file is refused");
        assert!(missing.to_string().contains("missing"), "{missing}");
    }

    #[test]
    fn an_existing_absolute_file_is_accepted() {
        let file = std::env::current_exe().expect("the test executable has a path");

        assert_eq!(local_file(&file.to_string_lossy()).expect("a file"), file.as_path());
    }

    #[test]
    fn the_surface_size_is_never_below_one_pixel() {
        assert_eq!(surface_size([10, 20, 1930, 1100]), (1920, 1080));
        assert_eq!(surface_size([5, 5, 5, 5]), (1, 1));
        assert_eq!(surface_size([9, 9, 1, 1]), (1, 1));
    }
}
