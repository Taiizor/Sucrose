//! The Application engine (TYPE-06, D-28, D-29): the picture is the main window of a program the theme names. The renderer
//! starts the exe from the theme folder in a kill-on-close job of its own, waits for its real window and embeds it in the
//! desktop surface and keeps watching it: a window the program moves is put back (a capped number of times), a main window
//! it destroys and makes anew is embedded again, and a program that ends or keeps fighting ends the renderer as a failed
//! start. The program has no timeline, so there is no clock; its volume is the level of its audio sessions, which the renderer's
//! audio controller carries; pause and input arrive in a later plan.

use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

use sucrose_core::settings::Stretch;
use sucrose_engine::{Engine, EngineClock, EngineError, PauseLevel, Started, SurfacePump, engine::SurfaceHooks};
use sucrose_ipc::protocol::{Assignment, PlaybackSettings};
use sucrose_platform::{
    AppProcess, AppWindow, AppWindowError,
    app::{APP_WINDOW_TIMEOUT, WatchEvent, argument_tail},
};

/// The engine's name, for the log.
const NAME: &str = "Application";

/// Why the renderer ended after its program started, once it did; the engine hands it to the renderer.
type Failure = Arc<Mutex<Option<String>>>;

/// What the renderer's message loop gives the engine: waking it and asking it to stop.
#[derive(Clone)]
struct LoopCalls {
    /// Makes the loop call the pump's `on_wake`.
    wake: Arc<dyn Fn() + Send + Sync>,
    /// Makes the loop end.
    quit: Arc<dyn Fn() + Send + Sync>,
}

/// The reason a failed Application renderer reports: the program's file name and what happened.
fn reason(name: &str, what: &str) -> String {
    format!("Application: {name} {what}.")
}

/// The failure of waiting for the program's window, logged and as the reason the user sees.
fn wait_failure(name: &str, error: AppWindowError) -> EngineError {
    let what = match error {
        AppWindowError::Timeout => {
            tracing::error!(program = %name, "the application showed no window in time");
            "didn't show a window in time"
        }
        AppWindowError::Exited => {
            tracing::error!(program = %name, "the application ended before it showed a window");
            "has ended"
        }
        AppWindowError::Platform(error) => {
            tracing::error!(%error, program = %name, "cannot wait for the application's window");
            "could not be waited for"
        }
    };
    EngineError::Start {
        reason: reason(name, what),
    }
}

/// Starts the program of the Application theme `assignment` describes and embeds its window in the surface `wid`, on the
/// calling thread, which owns the surface and runs its message loop.
///
/// # Errors
/// [`EngineError::Start`] when the program cannot be started, shows no window in time, ends before it shows one, or its window
/// cannot be embedded.
pub fn start(wid: u64, assignment: &Assignment, hooks: SurfaceHooks) -> Result<Started, EngineError> {
    let SurfaceHooks { proxy, on_playing, .. } = hooks;
    let wake_proxy = proxy.clone();
    let calls = LoopCalls {
        wake: Arc::new(move || wake_proxy.wake()),
        quit: Arc::new(move || proxy.quit()),
    };
    start_with(wid, assignment, calls, on_playing.as_ref())
}

fn start_with(
    wid: u64,
    assignment: &Assignment,
    calls: LoopCalls,
    on_playing: &(dyn Fn() + Send + Sync),
) -> Result<Started, EngineError> {
    let exe = Path::new(&assignment.source);
    let name = exe
        .file_name()
        .map_or_else(|| "the program".to_owned(), |name| name.to_string_lossy().into_owned());
    let tail = argument_tail(assignment.arguments.as_deref());
    let failed = |what: &str| EngineError::Start {
        reason: reason(&name, what),
    };
    let mut process = AppProcess::start(exe, tail.as_deref(), Path::new(&assignment.theme_dir)).map_err(|error| {
        tracing::error!(%error, program = %name, "cannot start the application");
        failed("could not be started")
    })?;
    let window = process
        .wait_for_window(APP_WINDOW_TIMEOUT)
        .map_err(|error| wait_failure(&name, error))?;
    process.embed(&window, wid, assignment.rect).map_err(|error| {
        tracing::error!(%error, program = %name, "cannot embed the application's window");
        failed("could not be embedded")
    })?;
    log_embedded("application window embedded", &window, assignment.rect);
    process.watch_location(&window, wid, assignment.rect, Arc::clone(&calls.wake));
    on_playing();
    let failure = Failure::default();
    Ok(Started {
        engine: Arc::new(AppEngine {
            failure: Arc::clone(&failure),
        }),
        pump: Some(Box::new(AppPump {
            process,
            window,
            surface: wid,
            rect: assignment.rect,
            name,
            calls,
            failure,
            failed: false,
        })),
    })
}

/// Logs an embedded window with the fields the tests and the maintainer read.
fn log_embedded(message: &str, window: &AppWindow, rect: [i32; 4]) {
    tracing::info!(
        class = %window.class,
        hwnd = format_args!("{:#x}", window.hwnd),
        pid = window.pid,
        renderer_pid = std::process::id(),
        rect = ?rect,
        "{message}"
    );
}

/// The thread-safe handle: a program has nothing to set from another thread yet, but the renderer reads from it why the
/// program is over.
struct AppEngine {
    failure: Failure,
}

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

    /// A program has no volume of its own to set: its volume is the level of its audio sessions, which the renderer's audio
    /// controller carries (PLAY-02, D-045), so there is nothing to do here.
    fn set_volume(&self, _volume: u8) -> Result<(), EngineError> {
        Ok(())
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

    /// Why the program is over: it ended, keeps moving its window or never showed a new one.
    fn runtime_failure(&self) -> Option<String> {
        self.failure.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// The surface-thread half: it owns the program and its embedded window.
struct AppPump {
    process: AppProcess,
    window: AppWindow,
    surface: u64,
    /// The surface's rectangle on the virtual screen, kept for a window embedded again.
    rect: [i32; 4],
    /// The program's file name, for the reasons.
    name: String,
    calls: LoopCalls,
    failure: Failure,
    /// The renderer was asked to end because of a failure; nothing is watched any more.
    failed: bool,
}

impl AppPump {
    /// The program is over: the reason goes to the engine handle and the loop is asked to end, so that the renderer exits
    /// as a failed start (the restart budget applies, D-22).
    fn fail(&mut self, what: &str) {
        self.failed = true;
        *self.failure.lock().unwrap_or_else(PoisonError::into_inner) = Some(reason(&self.name, what));
        (self.calls.quit)();
    }

    /// The embedded window was destroyed: the program may make its main window again, so the same search runs, with the
    /// same timeout, and the new window is embedded.
    fn embed_again(&mut self) {
        tracing::info!(program = %self.name, "the application's window was destroyed, waiting for the next one");
        let window = match self.process.wait_for_window(APP_WINDOW_TIMEOUT) {
            Ok(window) => window,
            Err(error) => {
                let EngineError::Start { reason } = wait_failure(&self.name, error) else {
                    return;
                };
                self.failed = true;
                *self.failure.lock().unwrap_or_else(PoisonError::into_inner) = Some(reason);
                (self.calls.quit)();
                return;
            }
        };
        if let Err(error) = self.process.embed(&window, self.surface, self.rect) {
            tracing::error!(%error, program = %self.name, "cannot embed the application's new window");
            self.fail("could not be embedded");
            return;
        }
        log_embedded("application window embedded again", &window, self.rect);
        self.process
            .watch_location(&window, self.surface, self.rect, Arc::clone(&self.calls.wake));
        self.window = window;
    }
}

impl SurfacePump for AppPump {
    /// The watch woke the loop: the window keeps moving, the program ended or the window was destroyed.
    fn on_wake(&mut self) {
        if self.failed {
            return;
        }
        match self.process.take_watch_event() {
            WatchEvent::Quiet => {}
            WatchEvent::Fighting => {
                tracing::error!(program = %self.name, "the application keeps moving its window, the renderer ends");
                self.fail("keeps moving its window");
            }
            WatchEvent::Exited => {
                tracing::error!(program = %self.name, "the application has ended, the renderer ends");
                self.fail("has ended");
            }
            WatchEvent::Destroyed => self.embed_again(),
        }
    }

    fn on_timer(&mut self, _id: u32) -> bool {
        false
    }

    fn set_rect(&mut self, rect: [i32; 4]) {
        self.rect = rect;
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
        let calls = LoopCalls {
            wake: Arc::new(|| {}),
            quit: Arc::new(|| {}),
        };
        let error = start_with(0, &assignment(&path.to_string_lossy()), calls, &|| {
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
    fn the_engine_has_no_clock_loops_and_stretches_by_filling_and_leaves_the_volume_to_the_sessions() {
        let engine = AppEngine {
            failure: Failure::default(),
        };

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
        assert!(
            engine.set_volume(10).is_ok(),
            "the level of the sessions is the audio controller's"
        );
        assert_eq!(engine.runtime_failure(), None, "a program that runs has not failed");
    }

    #[test]
    fn the_reasons_name_the_program_and_say_what_happened() {
        assert_eq!(
            reason("app_wallpaper.exe", "didn't show a window in time"),
            "Application: app_wallpaper.exe didn't show a window in time."
        );
        let EngineError::Start { reason } = wait_failure("a.exe", AppWindowError::Exited) else {
            panic!("a program that ended is a start failure");
        };
        assert_eq!(reason, "Application: a.exe has ended.");
        let EngineError::Start { reason } = wait_failure("a.exe", AppWindowError::Timeout) else {
            panic!("a program without a window is a start failure");
        };
        assert_eq!(reason, "Application: a.exe didn't show a window in time.");
    }
}
