//! The mpv player behind the [`Engine`] trait: what the renderer used to do with a [`Player`] directly (load the
//! library, assemble the options, start the player), plus the clock reads the follower needs.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Receiver, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

use sucrose_core::{
    paths::{cache_dir, legacy_mpv_cache_dir},
    settings::Stretch,
};
use sucrose_engine::{
    PauseLevel,
    engine::{Engine, EngineClock, EngineError, Started},
    sync::frame_period,
};
use sucrose_ipc::protocol::{Assignment, PlaybackSettings};

use crate::{
    config::{embedding_options, generated_options, shader_cache_options, user_config_path},
    loader::{self, LoadError},
    player::{OpenOptions, Player, PlayerError, PlayerEvent},
    properties::{PropertyApplier, PropertySink, control_from_json, start_set, start_set_reporting},
};

/// The engine's name in the log.
const NAME: &str = "Mpv";

/// An mpv player embedded in the desktop surface, playing a video or GIF.
#[derive(Debug)]
pub struct MpvEngine {
    player: Player,
    /// The player's event channel; only the clock thread waits on it.
    events: Mutex<Option<Receiver<PlayerEvent>>>,
    /// The set's values and the volume they make with the wallpaper volume (PROP-05, D-06).
    applier: PropertyApplier,
    /// Where a Heavy pause stopped the file: `Some` while the decoder and the video output are released, with the position
    /// to resume from (D-044).
    released: Mutex<Option<Released>>,
}

/// What a Heavy pause remembers of the file it stopped.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Released {
    /// The playback position in seconds, when the first frame had been shown.
    position: Option<f64>,
}

/// Loads the bundled libmpv (only the renderer does, D-17) and starts the player embedded in the window `wid`, with
/// the options the assignment's settings lead to, or the user's own mpv config when there is one (D-10). mpv follows
/// its parent window by itself (on macOS the player's render path follows the view, and `wid` is that view), so no
/// [`SurfacePump`](sucrose_engine::SurfacePump) is returned. Must be called on the thread that pumps the surface's
/// messages: mpv hooks that thread to resize its child, and on macOS only the main thread can give the view its context.
pub fn start(wid: u64, assignment: &Assignment) -> Result<Started, EngineError> {
    let mpv = Arc::new(loader::load_default().map_err(load_failure)?);
    let shader_cache = shader_cache_dir();
    // The shader cache is always redirected, so that a user config cannot send it into the C# app's MpvPlayer folder.
    let mut embedding = embedding_options();
    embedding.extend(shader_cache_options(&shader_cache));
    // No audio is decoded until the service names this renderer the master clock (D-02): followers never play it.
    embedding.push(("aid", "no".to_owned()));
    let generated = generated_options(&assignment.settings, &shader_cache);
    // Only the path is taken from the C# app's folder; mpv reads the file and nothing is written there (D-08).
    let user_config = legacy_mpv_cache_dir().and_then(|dir| user_config_path(&dir));
    let options = OpenOptions {
        embedding: &embedding,
        generated: &generated,
        user_config: user_config.as_deref(),
    };
    let player = Player::open(mpv, wid, Path::new(&assignment.source), &options).map_err(player_failure)?;
    let events = Mutex::new(player.take_events());
    // The set's values go on after the hardening options, which the player applied while it opened (PROP-05).
    let applier = PropertyApplier::new(assignment.settings.volume);
    let set = start_set(
        assignment.properties.as_deref().map(Path::new),
        Path::new(&assignment.theme_dir),
    );
    let applied = applier.apply_set(&player, &set);
    tracing::info!(
        controls = set.list.len(),
        written = applied.written,
        failed = applied.failed.len(),
        refused = applied.refused.len(),
        "mpv properties applied"
    );
    Ok(Started {
        engine: Arc::new(MpvEngine {
            player,
            events,
            applier,
            released: Mutex::new(None),
        }),
        pump: None,
    })
}

/// The failure of loading libmpv, as the reason and repair hint the service shows (D-20). The full search list is in
/// the log; the user only needs to know the file is missing.
fn load_failure(error: LoadError) -> EngineError {
    tracing::error!(%error, hint = error.hint(), "libmpv cannot be loaded");
    let reason = match &error {
        LoadError::NotFound { .. } => "libmpv was not found.".to_owned(),
        other => other.to_string(),
    };
    EngineError::Missing {
        reason,
        hint: error.hint().to_owned(),
    }
}

/// The failure of creating the player or starting the file.
fn player_failure(error: PlayerError) -> EngineError {
    tracing::error!(%error, "cannot start the player");
    EngineError::Start {
        reason: error.to_string(),
    }
}

/// A command the player refused: the host logs it and goes on.
fn refused(error: PlayerError) -> EngineError {
    EngineError::Start {
        reason: error.to_string(),
    }
}

/// The folder for mpv's shader cache, inside Sucrose's own data (SUCROSE_DATA_DIR when set), created when missing.
fn shader_cache_dir() -> PathBuf {
    let dir = cache_dir().unwrap_or_else(std::env::temp_dir).join("mpv-shaders");
    if let Err(error) = std::fs::create_dir_all(&dir) {
        tracing::warn!(%error, path = %dir.display(), "cannot create the shader cache folder");
    }
    dir
}

impl Engine for MpvEngine {
    fn name(&self) -> &'static str {
        NAME
    }

    fn set_paused(&self, paused: bool, level: PauseLevel) -> Result<(), EngineError> {
        let mut released = self.released.lock().unwrap_or_else(PoisonError::into_inner);
        if paused {
            // Light first, always: the picture stays and the clock stops. Heavy then lets go of the decoder and the
            // video output; the surface holds the last picture meanwhile (D-044).
            self.player.set_paused(true).map_err(refused)?;
            if level == PauseLevel::Heavy && released.is_none() {
                let position = self.player.release().map_err(refused)?;
                tracing::info!(position = position.unwrap_or(0.0), "heavy pause");
                *released = Some(Released { position });
            }
            return Ok(());
        }
        if let Some(Released { position }) = released.take() {
            // The loop setting, the volume, the stretch and the audio role are player options: they are still set.
            if let Err(error) = self.player.restore(position) {
                // The file stays released; the next resume tries again.
                *released = Some(Released { position });
                return Err(refused(error));
            }
            tracing::info!(
                position = position.unwrap_or(0.0),
                loop_file = self.player.get_property_string("loop-file").as_deref().unwrap_or("?"),
                "heavy resume"
            );
        }
        self.player.set_paused(false).map_err(refused)
    }

    fn set_volume(&self, volume: u8) -> Result<(), EngineError> {
        // The wallpaper volume times the set's volume, not the wallpaper volume alone (D-06).
        self.applier
            .set_global(&self.player, volume)
            .map_err(|reason| EngineError::Start { reason })
    }

    fn set_loop(&self, looping: bool) -> Result<(), EngineError> {
        self.player.set_looping(looping).map_err(refused)
    }

    fn set_stretch(&self, stretch: Stretch) -> Result<(), EngineError> {
        self.player.set_stretch(stretch).map_err(refused)
    }

    fn set_audio(&self, on: bool) -> Result<(), EngineError> {
        self.player.set_audio(on).map_err(refused)
    }

    fn load_source(&self, source: &Path, settings: &PlaybackSettings) -> Result<(), EngineError> {
        // A new file replaces the stopped one: there is nothing left to resume.
        *self.released.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.player.load_source(source, settings).map_err(refused)
    }

    fn clock(&self) -> Option<&dyn EngineClock> {
        Some(self)
    }

    /// mpv says that playback started before the render thread has drawn the first frame of the file.
    #[cfg(target_os = "macos")]
    fn shows_resumed_picture(&self) -> bool {
        self.player.shows_newest_file()
    }

    fn apply_theme_set(&self, working_copy: Option<&Path>, theme_dir: &Path) -> Result<(), EngineError> {
        // The copy when it reads, else the theme's own file, else the built-in set: a theme without a copy gets defaults.
        let (set, from_working_copy) = start_set_reporting(working_copy, theme_dir);
        let applied = self.applier.replace_set(&self.player, &set);
        tracing::info!(
            controls = set.list.len(),
            written = applied.written,
            restored = applied.restored,
            failed = applied.failed.len(),
            refused = applied.refused.len(),
            from_working_copy,
            "theme set applied"
        );
        Ok(())
    }

    fn apply_property(&self, key: &str, control_json: &str) -> Result<(), EngineError> {
        // The text can hold a password: it is never logged and never quoted in an error.
        let control = control_from_json(key, control_json).map_err(|_| EngineError::Start {
            reason: format!("the change of {key} is not a valid control"),
        })?;
        let applied = self.applier.apply(&self.player, key, &control);
        if let Some(name) = applied.refused.first() {
            return Err(EngineError::Start {
                reason: format!("{name} is refused: it writes files, loads code or opens a channel"),
            });
        }
        if let Some((name, message)) = applied.failed.first() {
            return Err(EngineError::Start {
                reason: format!("mpv refused {name}: {message}"),
            });
        }
        Ok(())
    }
}

/// The player takes property writes by name; mpv's message is all that is passed on, never the value.
impl PropertySink for Player {
    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        self.set_property(name, value).map_err(|error| match error {
            PlayerError::Property { message, .. } => message,
            other => other.to_string(),
        })
    }

    fn get(&self, name: &str) -> Option<String> {
        self.get_property_string(name)
    }
}

impl EngineClock for MpvEngine {
    fn position_s(&self) -> Option<f64> {
        self.player.time_pos()
    }

    fn duration_s(&self) -> Option<f64> {
        self.player.duration()
    }

    /// From the container's frame rate, else mpv's estimate, else a default; only the container's value is final.
    fn frame_period(&self) -> (f64, bool) {
        let read = |name: &str| {
            self.player
                .get_property_string(name)
                .and_then(|value| value.trim().parse::<f64>().ok())
                .filter(|fps| fps.is_finite() && *fps > 0.0)
        };
        let container = read("container-fps");
        let fps = container.or_else(|| read("estimated-vf-fps"));
        (frame_period(fps), container.is_some())
    }

    fn speed(&self) -> f64 {
        self.player.speed()
    }

    fn set_speed(&self, speed: f64) -> Result<(), EngineError> {
        self.player.set_speed(speed).map_err(refused)
    }

    fn seek_exact(&self, position_s: f64) -> Result<(), EngineError> {
        self.player.seek_exact(position_s).map_err(refused)
    }

    fn is_paused(&self) -> bool {
        self.player.is_paused()
    }

    fn has_started(&self) -> bool {
        self.player.has_started()
    }

    fn start_failure(&self) -> Option<String> {
        self.player.start_failure()
    }

    fn loop_gen(&self) -> u32 {
        self.player.loop_gen()
    }

    fn wait_event(&self, timeout: Duration) -> bool {
        let guard = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(events) = guard.as_ref() else {
            drop(guard);
            thread::sleep(timeout);
            return false;
        };
        match events.recv_timeout(timeout) {
            Ok(_) => {
                // One wake covers a burst of events.
                while events.try_recv().is_ok() {}
                true
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => {
                drop(guard);
                thread::sleep(timeout);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_libmpv_is_reported_as_missing_with_its_repair_hint() {
        let error = load_failure(LoadError::NotFound { searched: Vec::new() });

        let EngineError::Missing { reason, hint } = error else {
            panic!("a missing library is not Missing: {error:?}");
        };
        assert_eq!(reason, "libmpv was not found.");
        assert!(hint.contains("fetch-engines") || hint.contains("reinstall"), "{hint}");
    }

    #[test]
    fn a_release_remembers_the_position_it_resumes_from() {
        let released = Released { position: Some(3.5) };
        assert_eq!(released, Released { position: Some(3.5) });
        assert_ne!(released, Released { position: None });
    }

    #[test]
    fn a_player_failure_is_a_start_failure() {
        let error = player_failure(PlayerError::CreateFailed);

        assert!(
            matches!(error, EngineError::Start { ref reason } if !reason.is_empty()),
            "{error:?}"
        );
    }
}
