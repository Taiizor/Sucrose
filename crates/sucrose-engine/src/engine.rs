//! The seam every engine plugs into: the renderer starts one engine through these traits and never names mpv or CEF
//! again (ENG-03). An engine is a thread-safe handle ([`Engine`]) the IPC and clock threads call, plus, when the engine
//! must be driven from the thread that owns the desktop surface, a [`SurfacePump`] that thread calls.

use std::{sync::Arc, time::Duration};

use sucrose_core::{compatible::DataGroup, settings::Stretch};
use sucrose_ipc::protocol::PlaybackSettings;
use sucrose_platform::{LoopProxy, LoopTimers, input::InputEvent};

use crate::PauseLevel;

/// Why an engine did not start or did not carry out a command. Every variant is a value with one reason and one repair
/// hint, never a panic (D-20); the host maps it to an exit code.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// The engine's files are missing or cannot be loaded.
    #[error("{reason}")]
    Missing {
        /// One sentence saying what is missing.
        reason: String,
        /// One sentence saying what the user can do about it.
        hint: String,
    },
    /// The engine could not start, or could not carry out a command.
    #[error("{reason}")]
    Start {
        /// One sentence saying what failed.
        reason: String,
    },
    /// The engine cannot do what was asked of it (or the renderer does not contain the engine the service named).
    #[error("{what} is not supported by this engine")]
    Unsupported {
        /// What was asked for.
        what: String,
    },
}

/// What the renderer gives the engine of the surface thread it runs on.
pub struct SurfaceHooks {
    /// Wakes the renderer's message loop; the engine calls it after it queued a command.
    pub proxy: LoopProxy,
    /// The loop's timers; the pump arms its timer through them.
    pub timers: LoopTimers,
    /// Called once, from the surface thread, when the first page finished loading: the first frame the user can see.
    pub on_playing: Arc<dyn Fn() + Send + Sync>,
    /// Called once, from the surface thread, after the first page loaded with the system data groups its
    /// `SucroseCompatible.json` needs; never called with an empty list (D-24).
    pub on_data_wanted: Arc<dyn Fn(Vec<DataGroup>) + Send + Sync>,
}

/// What the clock thread and the follower read from an engine that plays on a timeline (a video). Engines without a
/// timeline return no clock from [`Engine::clock`].
pub trait EngineClock: Send + Sync {
    /// The playback position in seconds, or `None` before the first frame.
    fn position_s(&self) -> Option<f64>;
    /// The length of the file in seconds, or `None` while it is unknown.
    fn duration_s(&self) -> Option<f64>;
    /// One frame of the playing video in seconds and whether the value is final (it came from the container, so it
    /// cannot change); an estimate or a default is read again on the next reading.
    fn frame_period(&self) -> (f64, bool);
    /// The playback speed, 1.0 normally.
    fn speed(&self) -> f64;
    /// Sets the playback speed; the follower's drift correction uses it.
    fn set_speed(&self, speed: f64) -> Result<(), EngineError>;
    /// Jumps to `position_s` seconds, exactly.
    fn seek_exact(&self, position_s: f64) -> Result<(), EngineError>;
    /// Whether playback is paused.
    fn is_paused(&self) -> bool;
    /// Whether the first frame of the current source was shown; before that there is no clock worth publishing.
    fn has_started(&self) -> bool;
    /// Why the source could not be played, once the engine gave up on it before its first frame.
    fn start_failure(&self) -> Option<String>;
    /// How many times the position wrapped back to the start so far.
    fn loop_gen(&self) -> u32;
    /// Waits up to `timeout` for the engine to report something the clock cares about (first frame, seek, loop wrap,
    /// pause change, start failure). `true` when something happened. Only the clock thread calls it.
    fn wait_event(&self, timeout: Duration) -> bool;
}

/// A wallpaper engine, driven from the IPC reader and the clock threads.
///
/// Every method is callable from any thread. An engine whose library is bound to one thread (CEF) queues the command
/// for the thread that owns the surface and returns at once.
pub trait Engine: Send + Sync {
    /// The engine's identity, for the log.
    fn name(&self) -> &'static str;
    /// Pauses or resumes. `level` is the migrated `PausePerformanceType` (D-22): Light resumes instantly, Heavy also
    /// frees resources and keeps the position. The renderer carries a Heavy pause out in two steps (D-044): `Light`
    /// first, then `Heavy` once the desktop surface holds the last picture, so Heavy may arrive while the engine is
    /// already paused at Light, and again while it is already released (no change then); a resume restores what
    /// Heavy released and plays on from the same position. An engine that cannot release anything treats Heavy like
    /// Light. No engine suspends a process or attaches a debugger to pause (PLAY-05).
    fn set_paused(&self, paused: bool, level: PauseLevel) -> Result<(), EngineError>;
    /// Sets the playback volume, 0..=100.
    fn set_volume(&self, volume: u8) -> Result<(), EngineError>;
    /// Mutes or unmutes the page with the engine's own per-page mute (PLAY-02, D-045): a web engine mutes the page it
    /// shows, so nothing stays muted after a renderer is killed. The value is kept for a page that is not there yet. Every
    /// other engine mutes through its own volume and answers [`EngineError::Unsupported`].
    fn set_page_mute(&self, _muted: bool) -> Result<(), EngineError> {
        Err(EngineError::Unsupported {
            what: "Muting a page".to_owned(),
        })
    }
    /// Sets whether the wallpaper loops (PLAY-01).
    fn set_loop(&self, looping: bool) -> Result<(), EngineError>;
    /// Sets the value of the `ShuffleMode` call of a web page (PLAY-01). Only a web engine has such a call; every other
    /// engine ignores it.
    fn set_shuffle(&self, _shuffle: bool) {}
    /// Sets how the wallpaper is fitted to the surface (DESK-05).
    fn set_stretch(&self, stretch: Stretch) -> Result<(), EngineError>;
    /// Turns audio output on or off; only the master clock plays audio (D-02). Engines without audio ignore it.
    fn set_audio(&self, _on: bool) -> Result<(), EngineError> {
        Ok(())
    }
    /// Plays `source` instead of the current file, without restarting the engine (D-26). `source` is an absolute path
    /// the service resolved after the theme gate. An engine that cannot returns [`EngineError::Unsupported`] and the
    /// service restarts the renderer instead.
    fn load_source(&self, source: &std::path::Path, settings: &PlaybackSettings) -> Result<(), EngineError>;
    /// The engine's clock, when it plays on a timeline.
    fn clock(&self) -> Option<&dyn EngineClock>;
    /// Whether the frame the desktop surface holds during a Heavy pause has to stay above the engine's own windows (D-044).
    /// CEF shows its window as soon as it resumes, and Chromium presents its first new frame into it a moment later, so a
    /// held frame below that window would show black for that moment; the renderer then keeps the frame above it from
    /// the hold on, and after a resume at least a second and until [`Engine::shows_resumed_picture`]. Every other engine
    /// shows its picture as soon as it covers the held frame, and answers `false`.
    fn held_frame_above(&self) -> bool {
        false
    }
    /// Whether an engine whose held frame stays above its windows ([`Engine::held_frame_above`]) shows its own picture
    /// again after a Heavy resume, so that the held frame can go. CEF does once Chromium has run two animation frames for
    /// the page after the resume. mpv on macOS answers too, because its clock starts before it has drawn: once a frame of
    /// the file it loaded last is on the view. Every other engine answers `true`, and its clock alone decides.
    fn shows_resumed_picture(&self) -> bool {
        true
    }
    /// Shows the developer tools of the page this engine plays (D-13). Only a web engine with developer tools does;
    /// every other engine answers [`EngineError::Unsupported`], which the renderer logs.
    fn open_devtools(&self) -> Result<(), EngineError> {
        Err(EngineError::Unsupported {
            what: "Developer tools".to_owned(),
        })
    }
    /// Tells the engine's page that one property changed in the properties editor (PROP-02): `control_json` is the
    /// control as its legacy JSON object text, the page gets its property call again for `key`. Only a web engine with
    /// a theme page of its own does; every other engine answers [`EngineError::Unsupported`], which the renderer logs.
    /// The text can hold a password: an engine never logs it.
    fn apply_property(&self, _key: &str, _control_json: &str) -> Result<(), EngineError> {
        Err(EngineError::Unsupported {
            what: "Property changes".to_owned(),
        })
    }
    /// Replaces the running property set with the new theme's on a Use in place (D-26, D-31 gap 2): `working_copy` is the
    /// new theme's working copy when that file exists, `theme_dir` its folder, so the engine can read the copy, else the
    /// theme's own file, else its built-in set, and show the values or the defaults without a restart. Only an engine
    /// with a property set implements it (mpv, libVLC); every other engine answers [`EngineError::Unsupported`], which the
    /// renderer logs and changes nothing. An engine never logs a value: it can be a password.
    fn apply_theme_set(
        &self,
        _working_copy: Option<&std::path::Path>,
        _theme_dir: &std::path::Path,
    ) -> Result<(), EngineError> {
        Err(EngineError::Unsupported {
            what: "Replacing the property set".to_owned(),
        })
    }
    /// Hands the engine the shared time base of the group it plays in (D-043): the instant, as Unix milliseconds, that
    /// renderers of one theme on several monitors count their content position from. An engine that follows it shows
    /// the position the instant gives (a GIF by frame index, a page by its media time); mpv follows the master clock
    /// of D-030 instead and keeps this default, which ignores it.
    fn set_time_base(&self, _epoch_unix_ms: u64) {}
    /// Hands the engine a snapshot of the system data its page asked for, each group with its JSON text (D-24). Only a
    /// web engine has a page to give it to; every other engine ignores it.
    fn push_data(&self, _data: Vec<(DataGroup, String)>) {}
    /// Whether this engine's page can use mouse and keyboard input (WAPI-07); the renderer registers raw input only for
    /// an engine that does (D-008).
    fn takes_input(&self) -> bool {
        false
    }
    /// Hands the engine one input event the renderer's filters let through (positions are on the virtual screen). Only
    /// a web engine has a page to give it to; every other engine ignores it. It never blocks and never logs the event
    /// (T-04-45).
    fn forward_input(&self, _event: &InputEvent) {}
    /// Gives the page the keyboard focus back after a click the desktop handled (debug session
    /// click-focus-goes-to-desktop, D15): the renderer asks for it at the release of the primary button when the shell
    /// had read the press, so its icons window took the keyboard of the input state the surface shares. Only an engine
    /// whose browser does not take the focus back by itself at that release implements it (WebView2); CEF's browser
    /// focuses its widget when it handles the posted release, and an engine without a page ignores it. It never blocks.
    fn focus_page(&self) {}
    /// Why this engine can no longer show its wallpaper after it started, once it knows (an Application program that
    /// ended or keeps moving its window). The renderer then ends as a failed start, so the restart budget applies and the
    /// service shows the reason (D-22). Engines that cannot fail this way return `None`.
    fn runtime_failure(&self) -> Option<String> {
        None
    }
}

/// The part of an engine that must run on the thread that owns the desktop surface (for CEF the thread that pumps its
/// message loop). The renderer's message loop calls it; it is deliberately not `Send`.
pub trait SurfacePump {
    /// The loop was woken: apply what other threads queued, then do the engine's own work.
    fn on_wake(&mut self);
    /// A loop timer fired. `true` when the pump owns that timer id.
    fn on_timer(&mut self, id: u32) -> bool;
    /// The view the engine draws into moved onto `rect` (left, top, right, bottom, physical pixels): move the engine's own
    /// window too. It is the surface's rectangle, or the whole picture when the surface shows a part of one (macOS, D-075).
    fn set_rect(&mut self, rect: [i32; 4]);
    /// Closes the engine's window and releases its resources; called before the surface is dropped.
    fn close(self: Box<Self>);
}

/// A started engine: the thread-safe handle and, when the engine needs one, its surface-thread pump.
pub struct Started {
    /// The handle the IPC reader and the clock thread use.
    pub engine: Arc<dyn Engine>,
    /// The pump the message loop drives, for engines bound to the surface thread.
    pub pump: Option<Box<dyn SurfacePump>>,
}

impl std::fmt::Debug for Started {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Started")
            .field("engine", &self.engine.name())
            .field("pump", &self.pump.is_some())
            .finish()
    }
}
