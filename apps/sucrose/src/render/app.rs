//! The Application engine (TYPE-06, D-28, D-29): the picture is the main window of a program the theme names. The renderer
//! starts the exe from the theme folder in a kill-on-close job of its own, waits for its real window and embeds it in the
//! desktop surface. The program has no timeline, so there is no clock; pause, volume and input arrive in a later plan.

use std::path::Path;

use sucrose_core::settings::Stretch;
use sucrose_engine::{Engine, EngineClock, EngineError, PauseLevel, Started, SurfacePump, engine::SurfaceHooks};
use sucrose_ipc::protocol::{Assignment, PlaybackSettings};
use sucrose_platform::{
    AppProcess, AppWindow, AppWindowError,
    app::{APP_WINDOW_TIMEOUT, argument_tail},
};

/// The engine's name, for the log.
const NAME: &str = "Application";

/// Starts the program of the Application theme `assignment` describes and embeds its window in the surface `wid`, on the
/// calling thread, which owns the surface and runs its message loop.
///
/// # Errors
/// [`EngineError::Start`] when the program cannot be started, shows no window in time, ends before it shows one, or its window
/// cannot be embedded.
pub fn start(wid: u64, assignment: &Assignment, hooks: SurfaceHooks) -> Result<Started, EngineError> {
    start_with(wid, assignment, hooks.on_playing.as_ref())
}

fn start_with(
    wid: u64,
    assignment: &Assignment,
    on_playing: &(dyn Fn() + Send + Sync),
) -> Result<Started, EngineError> {
    let exe = Path::new(&assignment.source);
    let name = exe
        .file_name()
        .map_or_else(|| "the program".to_owned(), |name| name.to_string_lossy().into_owned());
    let tail = argument_tail(assignment.arguments.as_deref());
    let failed = |what: &str| EngineError::Start {
        reason: format!("Application: {name} {what}."),
    };
    let mut process = AppProcess::start(exe, tail.as_deref(), Path::new(&assignment.theme_dir)).map_err(|error| {
        tracing::error!(%error, program = %name, "cannot start the application");
        failed("could not be started")
    })?;
    let window = process
        .wait_for_window(APP_WINDOW_TIMEOUT)
        .map_err(|error| match error {
            AppWindowError::Timeout => {
                tracing::error!(program = %name, "the application showed no window in time");
                failed("didn't show a window in time")
            }
            AppWindowError::Exited => {
                tracing::error!(program = %name, "the application ended before it showed a window");
                failed("ended before it showed a window")
            }
            AppWindowError::Platform(error) => {
                tracing::error!(%error, program = %name, "cannot wait for the application's window");
                failed("could not be waited for")
            }
        })?;
    process.embed(&window, wid, assignment.rect).map_err(|error| {
        tracing::error!(%error, program = %name, "cannot embed the application's window");
        failed("could not be embedded")
    })?;
    tracing::info!(
        class = %window.class,
        hwnd = format_args!("{:#x}", window.hwnd),
        pid = window.pid,
        renderer_pid = std::process::id(),
        rect = ?assignment.rect,
        "application window embedded"
    );
    on_playing();
    Ok(Started {
        engine: std::sync::Arc::new(AppEngine),
        pump: Some(Box::new(AppPump {
            process,
            window,
            surface: wid,
        })),
    })
}

/// The thread-safe handle: a program has nothing to set from another thread yet.
struct AppEngine;

impl Engine for AppEngine {
    fn name(&self) -> &'static str {
        NAME
    }

    /// A pause that leaves the program alone arrives in a later plan (PLAY-05); until then it is refused, never pretended.
    fn set_paused(&self, _paused: bool, _level: PauseLevel) -> Result<(), EngineError> {
        Err(EngineError::Unsupported {
            what: "Pausing an Application wallpaper".to_owned(),
        })
    }

    /// The volume of the program's audio sessions arrives in a later plan (PLAY-02).
    fn set_volume(&self, _volume: u8) -> Result<(), EngineError> {
        Err(EngineError::Unsupported {
            what: "The volume of an Application wallpaper".to_owned(),
        })
    }

    /// A program has no timeline to loop.
    fn set_loop(&self, _looping: bool) -> Result<(), EngineError> {
        Ok(())
    }

    /// The program's window fills the surface whatever the mode is.
    fn set_stretch(&self, _stretch: Stretch) -> Result<(), EngineError> {
        Ok(())
    }

    /// Another program means another process: a Use restarts the renderer.
    fn load_source(&self, _source: &Path, _settings: &PlaybackSettings) -> Result<(), EngineError> {
        Err(EngineError::Unsupported {
            what: "Playing another application in place".to_owned(),
        })
    }

    fn clock(&self) -> Option<&dyn EngineClock> {
        None
    }
}

/// The surface-thread half: it owns the program and its embedded window.
struct AppPump {
    process: AppProcess,
    window: AppWindow,
    surface: u64,
}

impl SurfacePump for AppPump {
    fn on_wake(&mut self) {}

    fn on_timer(&mut self, _id: u32) -> bool {
        false
    }

    fn set_rect(&mut self, rect: [i32; 4]) {
        self.process.move_to(&self.window, self.surface, rect);
    }

    /// Dropping the process ends the program's whole tree, before the surface its window is embedded in goes.
    fn close(self: Box<Self>) {
        drop(self);
    }
}

#[cfg(test)]
mod tests {
    use sucrose_core::{settings::EngineType, theme::WallpaperType};
    use sucrose_engine_web::profile::ProfileKind;
    use sucrose_ipc::protocol::{InputSettings, WebOptions};

    use super::*;

    fn assignment(source: &str) -> Assignment {
        Assignment {
            slot: 0,
            monitor: "M".to_owned(),
            rect: [0, 0, 100, 100],
            source: source.to_owned(),
            settings: PlaybackSettings::default(),
            kind: WallpaperType::Application,
            engine: EngineType::AuroraLive,
            theme_dir: std::env::temp_dir().to_string_lossy().into_owned(),
            web: WebOptions::default(),
            input: InputSettings::default(),
            web_profile: ProfileKind::Ephemeral,
            time_base: None,
            properties: None,
            properties_kind: None,
            arguments: None,
        }
    }

    #[test]
    fn a_program_that_cannot_start_is_a_start_error_naming_it_and_nothing_is_reported_as_playing() {
        let path = std::env::temp_dir().join("sucrose-no-such-program.exe");
        let error = start_with(0, &assignment(&path.to_string_lossy()), &|| {
            unreachable!("nothing plays when the program does not start")
        })
        .expect_err("a missing exe cannot start");

        assert!(
            matches!(&error, EngineError::Start { reason }
                if reason == "Application: sucrose-no-such-program.exe could not be started."),
            "{error:?}"
        );
    }

    #[test]
    fn the_engine_has_no_clock_loops_and_stretches_by_filling_and_refuses_what_it_cannot_do_yet() {
        let engine = AppEngine;

        assert_eq!(engine.name(), "Application");
        assert!(engine.clock().is_none());
        assert!(engine.set_loop(true).is_ok());
        assert!(engine.set_stretch(Stretch::UniformToFill).is_ok());
        assert!(matches!(
            engine.load_source(Path::new("a.exe"), &PlaybackSettings::default()),
            Err(EngineError::Unsupported { .. })
        ));
        assert!(matches!(
            engine.set_paused(true, PauseLevel::Light),
            Err(EngineError::Unsupported { .. })
        ));
        assert!(matches!(engine.set_volume(10), Err(EngineError::Unsupported { .. })));
    }
}
