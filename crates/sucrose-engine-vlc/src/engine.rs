//! The libVLC player behind the [`Engine`] trait: loads the bundled libVLC (only the renderer does, D-028), builds the
//! player embedded in the surface window and plays the file, with the clock reads the follower needs (D-030).

use std::{path::Path, sync::Arc, time::Duration};

use sucrose_core::settings::Stretch;
use sucrose_engine::{
    PauseLevel, SurfacePump,
    engine::{Engine, EngineClock, EngineError, Started},
};
use sucrose_ipc::protocol::{Assignment, PlaybackSettings};

#[cfg(windows)]
use crate::window::VideoWindow;
use crate::{
    loader::{self, LoadError},
    player::Player,
    properties::{Adjust, VlcApplier, VlcSink, control_from_json, start_set, start_set_reporting},
};

/// The engine's name in the log.
const NAME: &str = "Vlc";

/// A libVLC player embedded in the desktop surface, playing a video.
pub struct VlcEngine {
    player: Player,
    applier: VlcApplier,
}

/// Prepares the renderer process for libVLC. The renderer calls it on its main thread at its start, after its log is
/// open and before it attaches its surface: on macOS it names libVLC's plugins to it
/// ([`loader::set_plugin_folder`]). A missing libVLC is left to [`start`], which reports it.
pub fn prepare_process() {
    if cfg!(target_os = "macos")
        && let Some(library) = loader::exe_folder().and_then(|folder| loader::locate(&folder, None))
    {
        loader::set_plugin_folder(&library);
    }
}

/// Loads the bundled libVLC (only the renderer does) and starts the player in the surface window `wid` (on macOS the
/// surface's view, after [`prepare_process`]): on Windows in a
/// child window of the surface ([`VideoWindow`]) that keeps libVLC's own windows below the frame the surface holds
/// during a Heavy pause. libVLC follows its parent window by itself; the returned [`SurfacePump`] gives that window and
/// the player the new size, which the stretch mode needs (DESK-05): the surface's, or the whole picture's where the
/// surface shows a part of one (D-075). The calling thread must own the surface.
///
/// # Errors
/// When libVLC is missing, the window cannot be created or libVLC cannot play the file.
pub fn start(wid: u64, assignment: &Assignment) -> Result<Started, EngineError> {
    let vlc = loader::load_default().map_err(load_failure)?;
    let size = view_size(assignment);
    #[cfg(windows)]
    let window = VideoWindow::create(wid, size)?;
    #[cfg(windows)]
    let target = window.handle();
    #[cfg(not(windows))]
    let target = wid;
    let player = match Player::open(vlc, Some(target), &assignment.source, &assignment.settings, size, &[]) {
        Ok(player) => player,
        Err(error) => {
            // The player is gone and nothing renders into the window any more.
            #[cfg(windows)]
            window.destroy();
            return Err(error);
        }
    };
    let applier = VlcApplier;
    // The set's picture controls and speed go on once the player plays; volume and mute are the audio controller's (PROP-05).
    let set = start_set(
        assignment.properties.as_deref().map(Path::new),
        Path::new(&assignment.theme_dir),
    );
    let applied = applier.apply_set(&player, &set);
    tracing::info!(
        controls = set.list.len(),
        written = applied.written,
        failed = applied.failed.len(),
        not_applied = applied.not_applied.len(),
        "vlc properties applied"
    );
    tracing::info!(
        version = %player.version(),
        path = %player.library_path().display(),
        volume = assignment.settings.volume,
        looping = assignment.settings.looping,
        "vlc player started"
    );
    let engine = Arc::new(VlcEngine { player, applier });
    Ok(Started {
        engine: Arc::clone(&engine) as Arc<dyn Engine>,
        pump: Some(Box::new(SizePump {
            engine,
            #[cfg(windows)]
            window,
        })),
    })
}

/// The failure of loading libVLC, as the reason and repair hint the service shows (D-20).
fn load_failure(error: LoadError) -> EngineError {
    tracing::error!(%error, hint = error.hint(), "libVLC cannot be loaded");
    let reason = match &error {
        LoadError::NotFound { .. } => "libVLC was not found.".to_owned(),
        LoadError::UnsupportedVersion { found } if found.is_empty() => "libVLC reports no version.".to_owned(),
        other => other.to_string(),
    };
    EngineError::Missing {
        reason,
        hint: error.hint().to_owned(),
    }
}

/// The size of the view the assignment gives libVLC: the surface's, or that of the picture the surface shows a part of.
fn view_size(assignment: &Assignment) -> (u32, u32) {
    size_of(assignment.view_rect())
}

/// The width and height of a rectangle (left, top, right, bottom) in pixels.
fn size_of([left, top, right, bottom]: [i32; 4]) -> (u32, u32) {
    (
        u32::try_from(right.saturating_sub(left)).unwrap_or(0),
        u32::try_from(bottom.saturating_sub(top)).unwrap_or(0),
    )
}

/// The part of the engine the surface thread drives: the new size of the surface, for the window libVLC plays in and
/// the stretch mode.
struct SizePump {
    engine: Arc<VlcEngine>,
    /// The window libVLC plays in; it goes with the surface, after the player (see [`VideoWindow`]).
    #[cfg(windows)]
    window: VideoWindow,
}

impl SurfacePump for SizePump {
    fn on_wake(&mut self) {}

    fn on_timer(&mut self, _id: u32) -> bool {
        false
    }

    fn set_rect(&mut self, rect: [i32; 4]) {
        let size = size_of(rect);
        #[cfg(windows)]
        self.window.resize(size);
        self.engine.player.set_size(size);
    }

    fn close(self: Box<Self>) {
        // The renderer drops its own handle after this one, so the player ends before the surface it is embedded in.
    }
}

impl Engine for VlcEngine {
    fn name(&self) -> &'static str {
        NAME
    }

    fn set_paused(&self, paused: bool, level: PauseLevel) -> Result<(), EngineError> {
        self.player.set_paused(paused, level == PauseLevel::Heavy)
    }

    /// libVLC's volume is the Windows audio session's level (measured, plan 04-74), which the renderer's audio controller
    /// sets for the process tree (PLAY-02, D-045); there the player's own volume stays at 100. macOS has no volume per
    /// process, so there the player's own volume carries the level the person hears ([`Player::set_volume`]).
    fn set_volume(&self, volume: u8) -> Result<(), EngineError> {
        if cfg!(target_os = "macos") {
            self.player.set_volume(volume)?;
        }
        Ok(())
    }

    fn set_page_mute(&self, muted: bool) -> Result<(), EngineError> {
        self.player.set_page_mute(muted)
    }

    fn set_loop(&self, looping: bool) -> Result<(), EngineError> {
        self.player.set_loop(looping)
    }

    fn set_stretch(&self, stretch: Stretch) -> Result<(), EngineError> {
        self.player.set_stretch(stretch)
    }

    fn set_audio(&self, on: bool) -> Result<(), EngineError> {
        self.player.set_audio(on)
    }

    fn load_source(&self, source: &Path, settings: &PlaybackSettings) -> Result<(), EngineError> {
        self.player.load_source(source, settings)
    }

    fn clock(&self) -> Option<&dyn EngineClock> {
        Some(self)
    }

    /// After a Heavy pause libVLC creates its windows again, shows them black and then the start of the file until its
    /// seek lands, and raises them above their siblings; so the held frame stays above the window libVLC plays in (as
    /// for Media Foundation and CEF) and goes once libVLC plays past the saved position. macOS too: libVLC makes its view
    /// again and shows black until its first picture. Where the surface's copy has no picture, nothing is held and the
    /// pause stays at Light by itself.
    fn held_frame_above(&self) -> bool {
        cfg!(any(windows, target_os = "macos"))
    }

    fn shows_resumed_picture(&self) -> bool {
        self.player.has_started()
    }

    fn apply_theme_set(&self, working_copy: Option<&Path>, theme_dir: &Path) -> Result<(), EngineError> {
        // The copy when it reads, else the theme's own file, else the built-in set: a theme without a copy gets defaults.
        let (set, from_working_copy) = start_set_reporting(working_copy, theme_dir);
        let applied = self.applier.replace_set(&self.player, &set);
        // Volume and mute are the audio controller's; the values are never logged.
        tracing::info!(
            controls = set.list.len(),
            written = applied.written,
            restored = applied.restored,
            failed = applied.failed.len(),
            not_applied = applied.not_applied.len(),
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
        if let Some(key) = applied.not_applied.first() {
            return Err(EngineError::Unsupported {
                what: format!("The property {key}"),
            });
        }
        if let Some((name, message)) = applied.failed.first() {
            return Err(EngineError::Start {
                reason: format!("libVLC refused {name}: {message}"),
            });
        }
        Ok(())
    }
}

/// The player takes the set's picture and speed writes; the reason is all that is passed on, never the value.
impl VlcSink for Player {
    fn set_adjust(&self, adjust: Adjust, value: f32) -> Result<(), String> {
        Player::set_adjust(self, adjust, value).map_err(|error| error.to_string())
    }

    fn set_set_speed(&self, speed: f64) -> Result<(), String> {
        Player::set_set_speed(self, speed).map_err(|error| error.to_string())
    }
}

impl EngineClock for VlcEngine {
    fn position_s(&self) -> Option<f64> {
        self.player.position_s()
    }

    fn duration_s(&self) -> Option<f64> {
        self.player.duration_s()
    }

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
        self.player.seek_exact(position_s)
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
        self.player.wait_event(timeout)
    }
}

#[cfg(test)]
mod tests {
    use sucrose_core::{settings::EngineType, theme::WallpaperType};
    use sucrose_engine_web::profile::ProfileKind;
    use sucrose_ipc::protocol::{InputSettings, WebOptions};

    use super::*;
    use crate::options::stretch_args;

    #[test]
    fn a_part_of_a_span_is_fitted_to_the_whole_picture_its_view_holds() {
        // Two displays of 1920x1080 side by side: the view is as large as both, the surface shows the second one's half.
        let part = Assignment {
            slot: 1,
            monitor: "test".to_owned(),
            rect: [1920, 0, 3840, 1080],
            source: "/themes/clip.mp4".to_owned(),
            settings: PlaybackSettings::default(),
            kind: WallpaperType::Video,
            engine: EngineType::VlcPlayerLive,
            theme_dir: "/themes".to_owned(),
            web: WebOptions::default(),
            input: InputSettings::default(),
            web_profile: ProfileKind::Ephemeral,
            time_base: None,
            properties: None,
            properties_kind: None,
            arguments: None,
            picture: Some([0, 0, 3840, 1080]),
        };

        let size = view_size(&part);

        assert_eq!(size, (3840, 1080));
        assert_eq!(
            stretch_args(Stretch::UniformToFill, size).crop.as_deref(),
            Some("3840:1080"),
            "a crop of one display would leave black bars"
        );
        let alone = Assignment { picture: None, ..part };
        assert_eq!(view_size(&alone), (1920, 1080));
    }

    #[test]
    fn a_missing_libvlc_is_reported_as_missing_with_its_repair_hint() {
        let error = load_failure(LoadError::NotFound { searched: Vec::new() });

        let EngineError::Missing { reason, hint } = error else {
            panic!("a missing library is not Missing: {error:?}");
        };
        assert_eq!(reason, "libVLC was not found.");
        assert!(hint.contains("fetch-engines"), "{hint}");
    }

    #[test]
    fn a_libvlc_of_another_major_version_is_reported_as_missing_not_played() {
        let error = load_failure(LoadError::UnsupportedVersion {
            found: "4.0.0-dev".to_owned(),
        });

        let EngineError::Missing { reason, hint } = error else {
            panic!("an unsupported version is not Missing: {error:?}");
        };
        assert!(reason.contains("4.0.0-dev"), "{reason}");
        assert!(hint.contains("3.x"), "{hint}");
    }
}
