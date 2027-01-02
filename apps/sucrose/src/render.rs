//! Renderer mode (`sucrose --render <slot>`): connects to the service, receives its assignment and keeps a surface
//! behind the desktop icons until it is told to stop.

use std::{
    path::Path,
    process::ExitCode,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context as _, bail};
use sucrose_core::compatible::DataGroup;
use sucrose_core::properties::read_properties;
use sucrose_core::settings::InputType;
use sucrose_engine::engine::SurfaceHooks;
use sucrose_engine::{
    Engine, EngineClock, EngineError, EngineId, PauseLevel, Started,
    sync::{Follower, SyncAction, drift_s},
};
use sucrose_engine_web::pages::{GeneratedPage, SucroseLevels, sucrose_levels};
use sucrose_ipc::{
    Connection, IpcError,
    blob::{Outcome, Reassembler},
    connect,
    protocol::{Assignment, ClockTick, PROTOCOL_VERSION, PlaybackSettings, Role, ToRenderer, ToService},
};
use sucrose_platform::{
    DesktopSurface, DpiAwareness, EventLoop, Flow, LoopEnd, LoopEvent, LoopProxy, Permission, PermissionState,
    PlacementVerdict, Platform, RectPx,
    input::{
        InputEvent, InputFilter, KeyboardBack, LateReleases, PressGate, SHELL_PRESS_LIMIT, ShellPress, cursor_inside,
        devices, held_press, should_forward, should_post,
    },
    monotonic_ns,
};

/// How often and how long the renderer retries while the service is still opening its endpoint.
const CONNECT_ATTEMPTS: u32 = 20;
const CONNECT_PAUSE: Duration = Duration::from_millis(100);

mod app;
mod audio;
mod heavy;

use self::audio::{AudioController, REAPPLY, VolumeAt};
use self::heavy::{Heavy, Step};
use crate::portal_link::ask_service_to_open_portal;

/// Exit code for "the desktop surface could not be attached", reported to the service like any other start failure.
const EXIT_START_FAILURE: u8 = crate::supervisor::START_FAILED;

/// The hint for a failure that has no repair step of its own.
const CHECK_THE_LOG: &str = "Check the log for details.";

/// Exit code for "the message loop failed": the service counts it as a crash and starts a new renderer within the
/// restart budget, instead of reading a vanished wallpaper as a normal stop.
const EXIT_LOOP_FAILED: u8 = crate::supervisor::LOOP_FAILED;

/// Exit code for "libmpv is missing or cannot be loaded" (D-20).
const EXIT_ENGINE_MISSING: u8 = crate::supervisor::ENGINE_MISSING;

/// Exit code for "Windows destroyed the desktop surface" (a WM_DESTROY this renderer did not cause): the service
/// starts a new renderer, which does not count as a crash. A killed explorer.exe sends no such message, and a shell
/// restart is handled by the service, which closes and replaces every renderer on TaskbarCreated (D-11), so nothing
/// waits for this exit.
const EXIT_SURFACE_LOST: u8 = crate::supervisor::SURFACE_LOST;

/// The name of Sucrose's own property set in `Assignment::properties_kind` (the end of its working copy's file name).
const SUCROSE_KIND: &str = "Sucrose";

/// Where the level of a web renderer is applied (D-045, FLAG-04-51): a generated page applies it itself, a WebView2 theme page
/// (Web or Url) takes it from Sucrose's page script, so the sessions of the shared `msedgewebview2.exe` are never lowered, and
/// CEF's sessions, which belong to this process alone, carry it. Where the OS has no volume per process (`has_sessions`
/// false, macOS), a CEF theme page takes it from the page script too.
fn volume_at(id: EngineId, generated: bool, has_sessions: bool) -> VolumeAt {
    match (id, generated) {
        (_, true) => VolumeAt::GeneratedPage,
        (EngineId::OsWebView, false) => VolumeAt::PageScript,
        _ if !has_sessions => VolumeAt::PageScript,
        _ => VolumeAt::Sessions,
    }
}

/// Where the level of a video player's wallpaper is applied (libVLC, the built-in video player): on the audio sessions
/// of the renderer's process, and where the OS has no volume per process (`has_sessions` false, macOS) in the player's
/// own volume.
fn player_volume_at(has_sessions: bool) -> VolumeAt {
    if has_sessions {
        VolumeAt::Sessions
    } else {
        VolumeAt::Engine
    }
}

/// The values the Sucrose set starts with: the working copy's when there is one and it can be read, else the set as shipped.
/// An unreadable copy is reported once and the shipped values play (T-04-108 for this set).
fn sucrose_start_levels(copy: Option<&str>) -> SucroseLevels {
    let Some(copy) = copy else {
        return SucroseLevels::default();
    };
    match read_properties(Path::new(copy)) {
        Ok(properties) => {
            let levels = sucrose_levels(&properties);
            tracing::info!(
                volume = levels.volume,
                muted = levels.muted,
                "properties from working copy"
            );
            levels
        }
        Err(error) => {
            tracing::warn!(reason = %error, "the working copy of the Sucrose set cannot be used, the set as shipped plays");
            SucroseLevels::default()
        }
    }
}

/// How often the master publishes its clock when nothing happened, and how often the clock thread looks for work.
const CLOCK_PERIOD: Duration = Duration::from_secs(1);
const CLOCK_POLL: Duration = Duration::from_millis(100);

/// What happens to the wallpaper of a renderer, as far as its motion goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Motion {
    /// Its first frame is shown.
    Shown,
    /// It was paused, at either level.
    Paused,
    Resumed,
    /// The renderer is ending.
    Ended,
}

/// Whether the wallpaper of a renderer moves (D-087): from its first frame to its end, except while it is paused.
#[derive(Debug, Clone, Copy, Default)]
struct Moving {
    shown: bool,
    paused: bool,
    ended: bool,
}

impl Moving {
    fn note(&mut self, motion: Motion) {
        match motion {
            Motion::Shown => self.shown = true,
            Motion::Paused => self.paused = true,
            Motion::Resumed => self.paused = false,
            Motion::Ended => self.ended = true,
        }
    }

    fn moves(self) -> bool {
        self.shown && !self.paused && !self.ended
    }
}

/// Tells the OS while the wallpaper moves, so that it does not slow this process down meanwhile
/// ([`Platform::set_playing_activity`]).
struct PlayingActivity {
    moving: Mutex<Moving>,
    hold: Box<dyn Fn(bool) + Send + Sync>,
}

impl PlayingActivity {
    fn new(hold: impl Fn(bool) + Send + Sync + 'static) -> Self {
        Self {
            moving: Mutex::default(),
            hold: Box::new(hold),
        }
    }

    /// Takes `motion` in and tells the OS whether the wallpaper moves now.
    fn note(&self, motion: Motion) {
        let mut moving = self.moving.lock().unwrap_or_else(PoisonError::into_inner);
        moving.note(motion);
        // Told under the lock, so that two threads cannot tell it out of order; the platform does nothing when nothing
        // changes.
        (self.hold)(moving.moves());
    }
}

impl std::fmt::Debug for PlayingActivity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayingActivity")
            .field("moving", &self.moving)
            .finish_non_exhaustive()
    }
}

/// What the threads of a renderer share about its part in the master/follower scheme (D-02).
#[derive(Debug)]
struct SyncState {
    /// Whether this renderer is the master clock.
    master: AtomicBool,
    /// The volume the master plays at: the assignment's, or the service's latest SetVolume.
    volume: AtomicU8,
    /// Set when the clock thread should publish a reading without waiting for its period.
    kick: AtomicBool,
    /// Whether the video loops, so that a follower treats the loop end as a wrap and not as drift. A new source can
    /// change it.
    looping: AtomicBool,
    /// Set when a new source was loaded: the clock thread tells the service again that the wallpaper plays once the
    /// first frame of the new file is shown.
    reloaded: AtomicBool,
    /// Set by the clock thread when the file could not be played: the renderer exits with the start-failure code.
    start_failed: AtomicBool,
    /// What a Heavy pause shares between the IPC thread and the surface thread (D-044).
    heavy: Arc<Heavy>,
    /// The activity held while the wallpaper moves (D-087).
    activity: Arc<PlayingActivity>,
}

/// The newest rectangle the service asked for, with the picture the surface shows a part of when there is one
/// (D-075), waiting for the thread that owns the surface to apply it.
type PendingRect = Arc<Mutex<Option<(RectPx, Option<RectPx>)>>>;

/// Passes a reopen of the app on to the service on `endpoint`, which opens or raises the Portal as it does for a second
/// `sucrose`. The service may take seconds to answer, so it is asked on a thread of its own and the renderer goes on.
fn pass_reopen_on(endpoint: &str) {
    let endpoint = endpoint.to_owned();
    let spawned =
        thread::Builder::new()
            .name("reopen".to_owned())
            .spawn(move || match ask_service_to_open_portal(&endpoint) {
                Ok(reply) => tracing::info!(?reply, "reopen: asked the service for the Portal"),
                Err(error) => tracing::warn!(%error, "reopen: the service's answer was not read"),
            });
    if let Err(error) = spawned {
        tracing::warn!(%error, "reopen: cannot ask the service for the Portal");
    }
}

/// Runs the renderer for `slot` until the service closes the connection or asks it to stop.
pub fn run(slot: u8) -> anyhow::Result<ExitCode> {
    // Before any window or thread exists: engine threads inherit the process default (A15).
    let awareness = sucrose_platform::init_dpi_awareness();
    match awareness {
        DpiAwareness::PerMonitorV2 => tracing::info!(?awareness, "DPI awareness"),
        // macOS and Linux have no such setting of a process.
        DpiAwareness::NotApplicable => tracing::info!(?awareness, "DPI awareness not applicable on this OS"),
        _ => tracing::error!(
            ?awareness,
            "the renderer is not Per-Monitor-V2 aware, wallpaper rectangles may be scaled"
        ),
    }

    let endpoint = sucrose_ipc::service_endpoint()?;
    let mut connection = connect_with_retry(&endpoint.name)?;
    connection.send(&ToService::Hello {
        protocol_version: PROTOCOL_VERSION,
        pid: std::process::id(),
        slot,
    })?;
    tracing::info!(slot, protocol_version = PROTOCOL_VERSION, "Hello sent to the service");

    let Some(mut assignment) = wait_for_assignment(&mut connection)? else {
        return Ok(ExitCode::SUCCESS);
    };
    let rect = rect_px(assignment.rect);
    let picture = assignment.picture.map(rect_px);
    tracing::info!(slot = assignment.slot, monitor = %assignment.monitor, ?rect, "assignment received");

    // Before the message loop and the surface, while nothing else of this process reads its environment: macOS's libVLC
    // is told where its plugins are through a variable.
    if EngineId::from_legacy(assignment.engine) == EngineId::Vlc {
        sucrose_engine_vlc::engine::prepare_process();
    }

    let event_loop = EventLoop::new().context("cannot prepare the message loop")?;
    let surface = match sucrose_platform::attach_surface(rect, picture) {
        Ok(surface) => surface,
        Err(error) => {
            tracing::error!(%error, "cannot attach the desktop surface");
            report_failure(
                &mut connection,
                format!("the desktop surface could not be attached: {error}"),
                CHECK_THE_LOG,
            );
            return Ok(ExitCode::from(EXIT_START_FAILURE));
        }
    };

    log_video_adapter();

    // The service names the engine; the renderer starts it or refuses one its build does not contain (T-04-12).
    let id = EngineId::from_legacy(assignment.engine);
    // Sucrose's own mute and volume (D-06) are applied to this renderer's audio sessions, never told to the page: the web
    // engine gets no working copy for it, and the controller reads the copy itself.
    let is_web = matches!(id, EngineId::Cef | EngineId::OsWebView);
    let sucrose_set = is_web && assignment.properties_kind.as_deref() == Some(SUCROSE_KIND);
    let start_levels = sucrose_set.then(|| sucrose_start_levels(assignment.properties.take().as_deref()));
    let proxy = event_loop.proxy();
    // What a Heavy pause shares between the IPC thread and this one (D-044).
    let heavy = Arc::new(Heavy::default());
    // macOS is asked not to slow this process down while its wallpaper moves (D-087).
    let platform = sucrose_platform::current();
    let activity = Arc::new(PlayingActivity::new(move |on| platform.set_playing_activity(on)));
    // An engine without a clock (a page) reports its own first frame, from the thread that owns the surface, through
    // its own handle on the connection.
    let playing_writer = connection.try_clone().ok().map(|writer| Arc::new(Mutex::new(writer)));
    let on_playing: Arc<dyn Fn() + Send + Sync> = {
        let writer = playing_writer.clone();
        let heavy = Arc::clone(&heavy);
        let activity = Arc::clone(&activity);
        let proxy = proxy.clone();
        Arc::new(move || {
            if let Some(writer) = &writer {
                tell_playing(&mut writer.lock().unwrap_or_else(PoisonError::into_inner));
            }
            activity.note(Motion::Shown);
            heavy.first_frame_shown(&proxy);
        })
    };
    let on_data_wanted: Arc<dyn Fn(Vec<DataGroup>) + Send + Sync> = {
        let writer = playing_writer.clone();
        Arc::new(move |groups| {
            if let Some(writer) = &writer {
                tell_data_wanted(&mut writer.lock().unwrap_or_else(PoisonError::into_inner), groups);
            }
        })
    };
    let hooks = || SurfaceHooks {
        proxy: proxy.clone(),
        timers: event_loop.timers(),
        on_playing,
        on_data_wanted,
    };

    // Started here, on the thread that pumps the surface's messages: mpv hooks that thread to resize its child, and
    // CEF is bound to it.
    let Started { engine, pump } = match start_engine(id, surface.native_handle(), &assignment, hooks) {
        Ok(started) => started,
        Err(error) => {
            let (reason, hint, code) = engine_failure(&error);
            tracing::error!(%error, "cannot start the engine");
            report_failure(&mut connection, reason, hint);
            return Ok(ExitCode::from(code));
        }
    };
    tracing::info!(engine = engine.name(), "engine started");
    if let Some(epoch) = assignment.time_base {
        engine.set_time_base(epoch);
    }
    if engine.clock().is_none() && playing_writer.is_none() {
        // Nothing would ever tell the service that this wallpaper plays.
        tracing::error!("cannot keep a write handle for the playing report");
        if let Some(pump) = pump {
            pump.close();
        }
        report_failure(
            &mut connection,
            "the renderer could not prepare its connection".to_owned(),
            CHECK_THE_LOG,
        );
        return Ok(ExitCode::from(EXIT_START_FAILURE));
    }
    drop(playing_writer);
    let mut pump = pump;
    // The reader thread takes the connection; an engine that fails while it runs reports through this handle after the loop.
    let failure_writer = connection.try_clone().ok();
    // A web engine's page mute, volume and audio sessions are the audio controller's; a generated page (Gif, Video,
    // YouTube) applies the volume in the page, so its sessions are only kept at full volume, and so is a WebView2 theme
    // page, which takes its level from Sucrose's page script because its sessions belong to the msedgewebview2.exe other
    // WebView2 applications share (D-045, FLAG-04-51). libVLC's and Media Foundation's
    // volume is their session's level, so the controller carries it (below); on macOS libVLC's and AVFoundation's is their
    // player's own. mpv applies the volume in its
    // own player, so its controller only keeps this process's session at full volume while it plays the sound: Windows
    // starts a session at the level it kept for the executable, which a killed web renderer can have left low. The
    // built-in GIF renderer plays no sound.
    let audio = if is_web {
        Some(Arc::new(AudioController::new(
            Arc::from(sucrose_platform::current()),
            Arc::clone(&engine),
            std::process::id(),
            REAPPLY,
            assignment.settings.volume,
            start_levels,
            volume_at(
                id,
                GeneratedPage::for_kind(assignment.kind).is_some(),
                sucrose_platform::current().capabilities().audio_session_volume,
            ),
        )))
    } else if id == EngineId::Vlc {
        // libVLC's volume is the Windows audio session's level (measured in plan 04-74), so the controller carries the
        // wallpaper volume on the sessions and mutes the page with libVLC's audio track, never a session (D-045). The
        // renderer starts as a follower: it plays sound once the service names it the master.
        // macOS has no volume per process, so there libVLC's player takes the same level as its own volume.
        // The set's volume and mute (D-06) are carried the same way; its picture controls and speed are the player's.
        let set = sucrose_engine_vlc::properties::start_set(
            assignment.properties.as_deref().map(Path::new),
            Path::new(&assignment.theme_dir),
        );
        let (volume, muted) = sucrose_engine_vlc::properties::level_values(&set);
        let controller = Arc::new(
            AudioController::new(
                Arc::from(sucrose_platform::current()),
                Arc::clone(&engine),
                std::process::id(),
                REAPPLY,
                assignment.settings.volume,
                Some(SucroseLevels { volume, muted }),
                player_volume_at(sucrose_platform::current().capabilities().audio_session_volume),
            )
            .with_engine_set(),
        );
        controller.set_follower(true);
        Some(controller)
    } else if id == EngineId::BuiltInVideo {
        // Media Foundation's own volume cannot be shown to work: with it at 30, 100 and 0 the session level stayed 1.000 and the
        // stream's peak did not change (plan 04-77). The session level is what the audio probe measures, so the controller
        // carries the wallpaper volume on the sessions like libVLC's and mutes the media engine's stream, never a session
        // (D-045). The renderer starts as a follower: it plays sound once the service names it the master.
        // macOS has no volume per process, so AVFoundation's player takes the same level as its own volume.
        let at = player_volume_at(sucrose_platform::current().capabilities().audio_session_volume);
        let controller = Arc::new(AudioController::new(
            Arc::from(sucrose_platform::current()),
            Arc::clone(&engine),
            std::process::id(),
            REAPPLY,
            assignment.settings.volume,
            None,
            at,
        ));
        controller.set_follower(true);
        Some(controller)
    } else if id == EngineId::AppEmbedder {
        // The sessions of the program the renderer started sit in its process tree: the controller gives them the global
        // volume as the master and level 0 for a follower, a silence of the sound rules and a pause, never a mute (D-045).
        // The renderer starts as a follower: the program is heard once the service names it the master.
        Some(Arc::new(AudioController::for_application(
            Arc::from(sucrose_platform::current()),
            std::process::id(),
            REAPPLY,
            assignment.settings.volume,
        )))
    } else if id == EngineId::Mpv {
        Some(Arc::new(AudioController::for_player(
            Arc::from(sucrose_platform::current()),
            std::process::id(),
            REAPPLY,
        )))
    } else {
        None
    };
    let sync = Arc::new(SyncState {
        master: AtomicBool::new(false),
        volume: AtomicU8::new(assignment.settings.volume),
        kick: AtomicBool::new(false),
        looping: AtomicBool::new(assignment.settings.looping),
        reloaded: AtomicBool::new(false),
        start_failed: AtomicBool::new(false),
        heavy: Arc::clone(&heavy),
        activity: Arc::clone(&activity),
    });
    // The clock thread tells the service the wallpaper plays once the first frame is shown, and publishes the master's
    // clock. It is started before the connection moves into the reader thread, and joined before the engine is
    // dropped, so the engine still ends before the surface it is embedded in. An engine without a clock reports
    // its own first frame and has no clock thread.
    let has_clock = engine.clock().is_some();
    let clock_stop = Arc::new(AtomicBool::new(false));
    let clock_thread = match connection.try_clone() {
        Ok(writer) if has_clock => {
            let clock_engine = Arc::clone(&engine);
            let clock_sync = Arc::clone(&sync);
            let stop = Arc::clone(&clock_stop);
            let clock_proxy = proxy.clone();
            let clock_heavy = Arc::clone(&heavy);
            let spawned = thread::Builder::new().name("clock".to_owned()).spawn(move || {
                publish_clock(
                    writer,
                    clock_engine.as_ref(),
                    &clock_sync,
                    &stop,
                    &clock_proxy,
                    &clock_heavy,
                );
            });
            match spawned {
                Ok(handle) => Some(handle),
                Err(error) => {
                    tracing::warn!(%error, "cannot start the clock thread, this renderer cannot be the master");
                    None
                }
            }
        }
        Ok(_) => None,
        Err(error) => {
            tracing::warn!(%error, "cannot keep a write handle for the clock, this renderer cannot be the master");
            None
        }
    };
    if has_clock && clock_thread.is_none() {
        // Nobody else will announce it: without a clock thread the wallpaper is reported as playing right away.
        tell_playing(&mut connection);
        activity.note(Motion::Shown);
        heavy.first_frame_shown(&proxy);
    }
    // The reader thread only waits for the end of the session; the loop below must stay on this thread because the
    // surface was created here.
    let pending_rect = PendingRect::default();
    let reader_engine = Arc::clone(&engine);
    let reader_rect = Arc::clone(&pending_rect);
    let reader_proxy = proxy.clone();
    let reader_sync = Arc::clone(&sync);
    let reader_audio = audio.clone();
    let start = Played {
        pause_level: PauseLevel::from(assignment.settings.pause),
        source: assignment.source.clone(),
        settings: assignment.settings,
    };
    thread::Builder::new()
        .name("ipc-reader".to_owned())
        .spawn(move || {
            wait_for_close(
                &mut connection,
                reader_engine.as_ref(),
                &reader_rect,
                &reader_proxy,
                &reader_sync,
                reader_audio.as_deref(),
                start,
            );
            // Released before the loop is told to stop, so that the main thread drops the last handle and the
            // engine ends before the surface it is embedded in.
            drop(reader_engine);
            proxy.quit();
        })
        .context("cannot start the reader thread")?;
    // Raw input only for an engine whose page uses it and only for the devices the InputType leaves on: a renderer that
    // plays a video registers nothing (D-008).
    let input_filter = InputFilter {
        input_type: assignment.input.input_type,
        desktop_only: assignment.input.desktop_only,
    };
    let (want_mouse, want_keyboard) = devices(input_filter.input_type);
    let forwards_input = engine.takes_input() && (want_mouse || want_keyboard);
    if forwards_input {
        match event_loop.register_raw_input(want_mouse, want_keyboard) {
            Ok(()) => {
                // macOS gives keys only where the person allowed it; without that the registration holds for the mouse
                // alone.
                let keys = want_keyboard
                    && sucrose_platform::current().permission_state(Permission::InputMonitoring)
                        == Some(PermissionState::Granted);
                tracing::info!(mouse = want_mouse, keyboard = keys, "raw input registered");
            }
            Err(error) => tracing::warn!(%error, "cannot register raw input, the page gets no mouse or keyboard"),
        }
    }
    // Whether the OS told this renderer any input yet, only to log the first: a page that hears nothing is then told from
    // an OS that says nothing.
    let mut input_told = false;
    let mut current_rect = assignment.rect;
    let mut desktop_focus = DesktopFocus::new();
    // A keyboard-only wallpaper gets one click before its first key so the page has the keyboard focus (legacy).
    let mut focus_click_due = input_filter.input_type == InputType::OnlyKeyboard;
    // Whether the page's window had the keyboard focus at the last key, only to log when that changes.
    let mut page_focus_seen = None;
    // Gives the page the keyboard back once a click the shell handled is over (D15).
    let mut keyboard_back = KeyboardBack::default();
    // With InputDesktop on, keeps a click that another window (the taskbar, Start, a menu, a program) receives from the
    // page (D14, debug session taskbar-click-reaches-page).
    let mut press_gate = PressGate::new(input_filter.desktop_only);
    // macOS: a release that ended off the wallpaper's display goes to the page with the next event (06-CONTEXT D-65 (9)).
    let mut late_releases = LateReleases::for_this_os();
    // A wake means a new rectangle or, for an engine with a pump, queued commands: the surface is moved here because
    // only this thread may touch it, and the pump is the only thing that calls an engine bound to this thread. The
    // loop ends when the reader thread asks for it, or when Windows destroys the surface (the surface posts the quit
    // itself). A killed explorer.exe sends no such message; the service replaces the renderers on TaskbarCreated.
    let loop_timers = event_loop.timers();
    let mut heavy_step = Step::default();
    let loop_end = event_loop.run(|event| match event {
        LoopEvent::Wake => {
            heavy_step.on_wake(&heavy, &engine, loop_timers);
            let asked = pending_rect.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some((rect, picture)) = asked {
                current_rect = [rect.left, rect.top, rect.right, rect.bottom];
                place_surface(&surface, rect, picture);
                if let Some(pump) = pump.as_mut() {
                    pump.set_rect(view_rect(rect, picture));
                }
            }
            if let Some(pump) = pump.as_mut() {
                pump.on_wake();
            }
            Flow::Continue
        }
        LoopEvent::Timer(id) => {
            if !heavy_step.on_timer(id, &heavy, &engine, &surface, loop_timers)
                && let Some(pump) = pump.as_mut()
            {
                pump.on_timer(id);
            }
            Flow::Continue
        }
        LoopEvent::Quit => Flow::Exit,
        // The app was opened again and macOS told a renderer (06-PROBE.md, b_reopen_target).
        LoopEvent::Reopen => {
            pass_reopen_on(&endpoint.name);
            Flow::Continue
        }
        // Only this renderer's own monitor gets input: the cursor must be inside its rectangle (WAPI-07).
        LoopEvent::Input(event) => {
            if forwards_input {
                if !std::mem::replace(&mut input_told, true) {
                    tracing::debug!("the OS told the first input");
                }
                let position = event.position().or_else(sucrose_platform::cursor_position);
                let inside = position.is_some_and(|position| cursor_inside(current_rect, position));
                // Only looked up while InputDesktop is on, and at most once a second.
                let desktop = !input_filter.desktop_only || desktop_focus.is_desktop();
                // A key is not posted while the page's own window has the keyboard focus: Windows delivers the real key
                // to it then (the surface shares the shell's input state), and a posted copy would double it.
                let has_focus = || {
                    let focused = surface.has_keyboard_focus();
                    if page_focus_seen.replace(focused) != Some(focused) {
                        tracing::debug!(focused, "page keyboard focus changed, keys are posted only without it");
                    }
                    focused
                };
                // With InputDesktop on, a press goes to the page only when the window under the cursor belongs to the
                // desktop, and its release follows it (D14); the legacy app forwarded every click while the desktop was
                // in front.
                let forwarded =
                    press_gate.forwards(&event, should_forward(&input_filter, &event, inside, desktop), |at| {
                        let on_desktop = sucrose_platform::press_lands_on_desktop(at);
                        if !on_desktop {
                            tracing::debug!("press not posted, another window takes it (InputDesktop)");
                        }
                        on_desktop
                    });
                let posted = forwarded && should_post(&event, has_focus);
                for release in late_releases.due(&event, posted) {
                    engine.forward_input(&release);
                }
                let mut shell_press = None;
                if posted {
                    if focus_click_due && event.is_key() {
                        focus_click_due = false;
                        engine.forward_input(&InputEvent::FocusClick);
                    }
                    // A press is posted only once the shell has read the real one (at most SHELL_PRESS_LIMIT later):
                    // the surface shares the shell's input queue, and a page that took the mouse capture for a copy
                    // posted first got the real press as well (D13, debug session web-duplicate-mousedown).
                    if let Some((button, at)) = held_press(&event) {
                        let press = surface.wait_for_shell_press(button, at, SHELL_PRESS_LIMIT);
                        log_shell_press(press);
                        shell_press = Some(press);
                    }
                    engine.forward_input(&event);
                }
                // The shell handles a press it has read like a click on the desktop, and its icons window takes the
                // keyboard focus the surface shares; the keyboard goes back to the page at the release (D15, debug
                // session click-focus-goes-to-desktop), after the posted release.
                if keyboard_back.after(&event, posted, shell_press, sucrose_platform::primary_button) {
                    tracing::debug!("the page gets the keyboard focus back after a click the desktop handled");
                    engine.focus_page();
                }
            }
            Flow::Continue
        }
        // The service watches the monitors and the shell; a renderer learns about both through its own surface.
        // The service owns the session and power rules; a renderer never registers for them.
        // The OS ends the session: the service leaves nothing to clean up for a renderer, which ends with it.
        LoopEvent::DisplayChanged
        | LoopEvent::SpaceChanged
        | LoopEvent::ShellRestarted
        | LoopEvent::Session(_)
        | LoopEvent::Power(_)
        | LoopEvent::EndSession => Flow::Continue,
    });
    end_at_the_latest(END_LIMIT);
    // Nothing moves from here on; the process's end would end the activity too.
    activity.note(Motion::Ended);
    let surface_lost = surface.destroyed_externally();
    // Read before the engine is dropped: why a running engine can no longer show its wallpaper, when it knows.
    let runtime_failure = engine.runtime_failure();
    // The sessions get their full volume back while the engine's processes still own them.
    if let Some(audio) = &audio {
        audio.stop();
    }
    clock_stop.store(true, Ordering::SeqCst);
    if let Some(thread) = clock_thread
        && thread.join().is_err()
    {
        tracing::warn!("the clock thread panicked");
    }
    // The engine first: its window lives inside the surface.
    if let Some(pump) = pump {
        pump.close();
    }
    drop(engine);
    drop(surface);
    if let Some(reason) = runtime_failure {
        // The program of an Application wallpaper ended or keeps fighting its window: a failed start, so that the service
        // shows the reason and the restart budget applies (D-22).
        tracing::error!(%reason, "the engine cannot go on, the renderer exits as a failed start");
        if let Some(mut writer) = failure_writer {
            report_failure(&mut writer, reason, CHECK_THE_LOG);
        }
        return Ok(ExitCode::from(EXIT_START_FAILURE));
    }
    if sync.start_failed.load(Ordering::SeqCst) {
        tracing::error!("the video could not be played, the renderer exits as a failed start");
        return Ok(ExitCode::from(EXIT_START_FAILURE));
    }
    if loop_end == LoopEnd::Failed {
        tracing::error!("the message loop failed, the renderer exits so that the service starts a new one");
        return Ok(ExitCode::from(EXIT_LOOP_FAILED));
    }
    if surface_lost {
        // Not an error: Windows destroyed the surface (explorer.exe killed sends no such message; the service
        // replaces the renderers on TaskbarCreated), and mpv ending with its parent window is part of that.
        tracing::info!("Windows destroyed the desktop surface, the service starts a new renderer");
        return Ok(ExitCode::from(EXIT_SURFACE_LOST));
    }
    tracing::info!("the renderer stopped");
    Ok(ExitCode::SUCCESS)
}

/// Logs how a forwarded press waited for the shell, at debug level; never the button or the position.
fn log_shell_press(press: ShellPress) {
    match press {
        ShellPress::NotShared => tracing::debug!("press posted at once, the shell does not share it"),
        ShellPress::Read { waited } => tracing::debug!(?waited, "press posted after the shell read it"),
        ShellPress::TimedOut { waited } => {
            tracing::debug!(?waited, "the shell did not read the press in time, it is posted anyway");
        }
    }
}

/// How long the answer to "is the desktop in front" is kept, as in the legacy app (it re-checks every second).
const DESKTOP_RECHECK: Duration = Duration::from_secs(1);

/// How long a renderer may take to let go of its engine and its surface. It takes a fraction of a second; a web engine
/// writes its store first.
const END_LIMIT: Duration = Duration::from_secs(8);

/// Ends this process after `limit`, should it still be there. An engine's library can hang while it is let go of: in CI
/// run 53174266354 (macos-15-intel) libmpv had ended its file, and the renderer stood ten seconds later. On Windows the
/// job object ends such a renderer with its service; elsewhere it would stay, with its last picture over the desktop.
fn end_at_the_latest(limit: Duration) {
    let waits = thread::Builder::new().name("renderer-end".to_owned()).spawn(move || {
        thread::sleep(limit);
        tracing::warn!("the engine did not let go in time, the renderer ends without it");
        // The log is written by a thread of its own.
        thread::sleep(Duration::from_millis(200));
        sucrose_platform::end_process(i32::from(EXIT_LOOP_FAILED));
    });
    if let Err(error) = waits {
        tracing::warn!(%error, "the end of the renderer has no limit");
    }
}

/// Whether the desktop is in front, for `InputDesktop`. A lookup reads the foreground window, so
/// the answer is kept for [`DESKTOP_RECHECK`] instead of being asked for every mouse movement.
struct DesktopFocus {
    platform: Box<dyn Platform>,
    last: Option<(Instant, bool)>,
}

impl DesktopFocus {
    fn new() -> Self {
        Self {
            platform: sucrose_platform::current(),
            last: None,
        }
    }

    fn is_desktop(&mut self) -> bool {
        if let Some((at, answer)) = self.last
            && at.elapsed() < DESKTOP_RECHECK
        {
            return answer;
        }
        let answer = self.platform.desktop_in_front();
        self.last = Some((Instant::now(), answer));
        answer
    }
}

/// The rectangle a message carries as left, top, right and bottom.
fn rect_px([left, top, right, bottom]: [i32; 4]) -> RectPx {
    RectPx {
        left,
        top,
        right,
        bottom,
    }
}

/// The rectangle of the view the engine draws into, as [`Assignment::view_rect`] says it for the start: the whole picture
/// when the surface shows a part of one (D-075), else the surface's own.
fn view_rect(rect: RectPx, picture: Option<RectPx>) -> [i32; 4] {
    let RectPx {
        left,
        top,
        right,
        bottom,
    } = picture.unwrap_or(rect);
    [left, top, right, bottom]
}

/// Moves the surface onto `rect`, showing its part of `picture` when there is one, and logs where it landed.
fn place_surface(surface: &DesktopSurface, rect: RectPx, picture: Option<RectPx>) {
    match sucrose_platform::move_surface(surface, rect, picture) {
        Ok(placement) => {
            tracing::info!(
                target = ?placement.target,
                local = ?placement.local,
                parent = ?placement.parent,
                verdict = ?placement.verdict,
                "surface moved"
            );
            match placement.verdict {
                PlacementVerdict::Shown => {}
                PlacementVerdict::Misplaced => tracing::warn!(
                    target = ?placement.target,
                    actual = ?placement.actual,
                    "the surface did not land on its target"
                ),
                PlacementVerdict::PartlyHidden { .. } | PlacementVerdict::Hidden => tracing::warn!(
                    target = ?placement.target,
                    parent = ?placement.parent,
                    virtual_screen = ?placement.virtual_screen,
                    "the surface lies outside the desktop window"
                ),
            }
        }
        Err(error) => tracing::warn!(%error, ?rect, "cannot move the surface"),
    }
}

/// The reason and the repair hint the service shows the user (the tray tooltip) and logs for an engine that did not
/// start, and the exit code it reads as the cause: a missing engine, or a failed start (D-20).
fn engine_failure(error: &EngineError) -> (String, String, u8) {
    match error {
        EngineError::Missing { reason, hint } => (reason.clone(), hint.clone(), EXIT_ENGINE_MISSING),
        EngineError::Start { reason } => (reason.clone(), CHECK_THE_LOG.to_owned(), EXIT_START_FAILURE),
        EngineError::Unsupported { what } => (
            format!("{what} is not supported by this build."),
            "Choose another engine in Wallpaper settings.".to_owned(),
            EXIT_START_FAILURE,
        ),
    }
}

/// Tells the service why this renderer is about to exit. A failed send only costs the user the explanation: the
/// renderer exits with its code either way.
fn report_failure(connection: &mut Connection, reason: String, hint: impl Into<String>) {
    if let Err(error) = connection.send(&ToService::Failed {
        reason,
        hint: hint.into(),
    }) {
        tracing::warn!(%error, "cannot tell the service why the wallpaper did not start");
    }
}

/// Logs the GPU adapter the video device of this renderer gets. libmpv creates its Direct3D 11 device with no adapter
/// named (config.rs sets no `d3d11-adapter`), and so does `default_gpu_adapter`, so both get the adapter Windows picks
/// for this process from its GPU preference. The order of the adapter enumeration list says nothing about that, so
/// no entry of it is logged as the adapter in use. Finding it creates a Direct3D device (driver load, a device on the
/// discrete GPU), which a renderer with a low resource budget must not pay just for a log line, so it only runs when
/// debug logging is on (`SUCROSE_LOG=debug`).
fn log_video_adapter() {
    if !tracing::enabled!(tracing::Level::DEBUG) {
        return;
    }
    match sucrose_platform::current().default_gpu_adapter() {
        Some(adapter) => tracing::debug!(
            name = %adapter.name,
            luid = %adapter.luid,
            dedicated_mb = adapter.dedicated_video_memory_mb,
            "video GPU adapter"
        ),
        None => tracing::debug!("the default GPU adapter is unknown on this OS"),
    }
}

/// Starts the engine `id` on the surface window `wid`. An engine this build cannot run reports its own error, and no
/// engine is ever replaced by another one (T-04-12).
fn start_engine(
    id: EngineId,
    wid: u64,
    assignment: &Assignment,
    hooks: impl FnOnce() -> SurfaceHooks,
) -> Result<Started, EngineError> {
    match id {
        EngineId::Mpv => sucrose_engine_mpv::engine::start(wid, assignment),
        EngineId::Vlc => sucrose_engine_vlc::engine::start(wid, assignment),
        EngineId::Cef => sucrose_engine_cef::engine::start(wid, assignment, hooks()),
        // WKWebView where this build has it; else WebView2, whose own answer covers a system with neither.
        EngineId::OsWebView if sucrose_engine_webkit::BUILT => {
            sucrose_engine_webkit::engine::start(wid, assignment, hooks())
        }
        EngineId::OsWebView => sucrose_engine_webview2::engine::start(wid, assignment, hooks()),
        EngineId::BuiltInGif => sucrose_engine_gif::engine::start(wid, assignment, hooks()),
        // AVFoundation where this build has it; else Media Foundation, whose own answer covers a system with neither.
        EngineId::BuiltInVideo if sucrose_engine_avf::BUILT => {
            sucrose_engine_avf::engine::start(wid, assignment, hooks())
        }
        EngineId::BuiltInVideo => sucrose_engine_mf::engine::start(wid, assignment),
        EngineId::AppEmbedder => app::start(wid, assignment, hooks()),
    }
}

/// What one reply of the service to the Hello leads to.
#[derive(Debug)]
enum HelloReply {
    /// The renderer has its job.
    Assigned(Box<Assignment>),
    /// The service asked the renderer to stop.
    Stop,
    /// A message that means nothing before the assignment: the wait goes on.
    Skip,
}

/// Reads one reply to the Hello. A connection that ends before an assignment came is an error, not a normal stop:
/// the service drops the connection of a Hello it refuses, and a renderer that read that as a clean exit would stay
/// unrestarted for good (WR-16). A real stop is the `Close` message.
fn judge_hello_reply(reply: Result<ToRenderer, IpcError>) -> anyhow::Result<HelloReply> {
    match reply {
        Ok(ToRenderer::Assign(assignment)) => Ok(HelloReply::Assigned(Box::new(assignment))),
        Ok(ToRenderer::Close) => {
            tracing::info!("the service asked this renderer to close");
            Ok(HelloReply::Stop)
        }
        Err(IpcError::Closed) => bail!("the service closed the connection before it assigned a wallpaper"),
        // Controls only make sense once a wallpaper plays; before that the service has nothing to control. The
        // protocol never sends one first, so it is skipped and the wait goes on, as the log says.
        Ok(
            ToRenderer::Pause(_)
            | ToRenderer::SetVolume(_)
            | ToRenderer::SetRect(_)
            | ToRenderer::SetPicture { .. }
            | ToRenderer::SetRole(_)
            | ToRenderer::Clock(_)
            | ToRenderer::LoadSource { .. }
            | ToRenderer::OpenDevTools
            | ToRenderer::Data(_)
            | ToRenderer::SetLoop(_)
            | ToRenderer::SetShuffle(_)
            | ToRenderer::SetStretch(_)
            | ToRenderer::Blob { .. }
            | ToRenderer::TimeBase { .. }
            | ToRenderer::ApplyProperty { .. }
            | ToRenderer::SetPauseLevel(_),
        ) => {
            tracing::warn!("ignoring a control message that arrived before the assignment");
            Ok(HelloReply::Skip)
        }
        Err(error) => bail!("the service sent no valid assignment: {error}"),
    }
}

/// Waits for the service's answer to the Hello: `Some` for a job, `None` when the service asks to stop. An error
/// when the connection ends first (see [`judge_hello_reply`]), so the renderer exits with a code the budget counts.
fn wait_for_assignment(connection: &mut Connection) -> anyhow::Result<Option<Assignment>> {
    loop {
        match judge_hello_reply(connection.recv::<ToRenderer>())? {
            HelloReply::Assigned(assignment) => return Ok(Some(*assignment)),
            HelloReply::Stop => return Ok(None),
            HelloReply::Skip => {}
        }
    }
}

/// The album art of the Audio group as this renderer holds it: the chunks of one blob at a time are put back together, and
/// the newest complete text goes into every Audio snapshot before the page gets it (WAPI-06, Pitfall 7). The art is never
/// logged beyond its size (T-04-64).
#[derive(Default)]
struct Art {
    reader: Reassembler,
    /// The newest `ThumbnailString`; empty until a blob completed or when the track has no art.
    text: String,
}

impl Art {
    /// Takes one chunk. A blob that completes replaces the text; one that does not fit is dropped and logged once.
    fn blob(&mut self, id: u32, seq: u16, total: u16, bytes: &[u8]) {
        match self.reader.push(id, seq, total, bytes) {
            Outcome::Done(id, bytes) => match String::from_utf8(bytes) {
                Ok(text) => {
                    tracing::debug!(id, size = text.len(), "album art received");
                    self.text = text;
                }
                Err(_) => tracing::warn!(id, "the album art is not text, it is ignored"),
            },
            Outcome::Dropped(id, reason) => tracing::warn!(id, ?reason, "a chunked payload was dropped"),
            Outcome::Pending | Outcome::Ignored => {}
        }
    }

    /// `data` with the newest art in its Audio group. Without art, or without an Audio group, it is returned as it came.
    fn merge(&self, mut data: Vec<(DataGroup, String)>) -> Vec<(DataGroup, String)> {
        if self.text.is_empty() {
            return data;
        }
        for (group, text) in &mut data {
            if *group != DataGroup::Audio {
                continue;
            }
            // The text is the hub's compact JSON; it is written back the same way, with the art in its key.
            if let Ok(mut value) = serde_json::from_str::<serde_json::Value>(text)
                && let Some(slot) = value.get_mut("ThumbnailString")
            {
                *slot = serde_json::Value::String(self.text.clone());
                if let Ok(merged) = serde_json::to_string(&value) {
                    *text = merged;
                }
            }
        }
        data
    }
}

/// Applies the service's pause and volume commands to `engine` until the service asks the renderer to stop or the
/// connection ends. A new rectangle is handed to the main thread through `pending_rect` and `proxy`. `start` is what
/// the renderer plays from the start: its pause level is the level every pause is carried out at (a new source brings
/// the level of its own settings), and its source and settings tell a `LoadSource` for the same video from a new one.
fn wait_for_close(
    connection: &mut Connection,
    engine: &dyn Engine,
    pending_rect: &PendingRect,
    proxy: &LoopProxy,
    sync: &SyncState,
    audio: Option<&AudioController>,
    start: Played,
) {
    let mut pause_level = start.pause_level;
    let mut played = (start.source, start.settings);
    let mut following = FollowState::default();
    let mut art = Art::default();
    loop {
        match connection.recv::<ToRenderer>() {
            Ok(ToRenderer::Close) => {
                tracing::info!("the service asked this renderer to close");
                return;
            }
            // A Heavy pause is two steps: the Light pause now, the held picture and the engine's release after it (D-044).
            Ok(ToRenderer::Pause(paused)) => match sync.heavy.set_paused(engine, paused, pause_level, proxy) {
                Ok(()) => {
                    sync.activity
                        .note(if paused { Motion::Paused } else { Motion::Resumed });
                    tracing::info!(paused, level = ?pause_level, "pause changed");
                    // A program cannot be paused from outside (PLAY-05): its controller silences its sessions instead.
                    if let Some(audio) = audio {
                        audio.set_paused(paused);
                    }
                }
                Err(error) => tracing::warn!(%error, paused, "cannot change the pause state"),
            },
            Ok(ToRenderer::SetPauseLevel(kind)) => {
                // A pause that already holds is not redone: the next one is carried out at the new level.
                pause_level = PauseLevel::from(kind);
                tracing::info!(level = ?pause_level, "pause level changed");
            }
            Ok(ToRenderer::SetVolume(volume)) => {
                apply_volume(engine, sync, audio, volume);
                // The volume in force is what a later LoadSource is compared with.
                played.1.volume = volume;
            }
            Ok(ToRenderer::SetRect(rect)) => {
                // Only the newest rectangle matters, so a burst of changes collapses into one move.
                *pending_rect.lock().unwrap_or_else(PoisonError::into_inner) = Some((rect_px(rect), None));
                proxy.wake();
            }
            Ok(ToRenderer::SetPicture { rect, picture }) => {
                let asked = (rect_px(rect), picture.map(rect_px));
                *pending_rect.lock().unwrap_or_else(PoisonError::into_inner) = Some(asked);
                proxy.wake();
            }
            Ok(ToRenderer::OpenDevTools) => {
                // Only the Portal's Open DevTools button sends this (D-13); the service hears how it went.
                let opened = match engine.open_devtools() {
                    Ok(()) => {
                        tracing::info!(engine = engine.name(), "devtools opened");
                        true
                    }
                    // An engine without developer tools answers here; nothing else changes (D-13).
                    Err(error) => {
                        tracing::info!(engine = engine.name(), %error, "no developer tools to open");
                        false
                    }
                };
                if let Err(error) = connection.send(&ToService::DevToolsOpened(opened)) {
                    tracing::warn!(%error, "the service cannot be told how opening the developer tools went");
                }
            }
            // Handed to the engine as it is; an engine without a page ignores it.
            Ok(ToRenderer::Data(data)) => engine.push_data(art.merge(data)),
            Ok(ToRenderer::Blob { id, seq, total, bytes }) => art.blob(id, seq, total, &bytes),
            Ok(ToRenderer::SetRole(role)) => {
                apply_role(role, engine, sync, audio.is_some_and(AudioController::controls_engine));
                // A follower of a group plays no sound, whatever page it shows (Phase 2 D-02); only the master's sessions
                // are set.
                if let Some(audio) = audio {
                    audio.set_follower(role == Role::Follower);
                }
                following.reset(engine.clock().map_or(1.0, EngineClock::speed));
            }
            Ok(ToRenderer::Clock(tick)) => {
                if let Some(clock) = engine.clock() {
                    follow_clock(&tick, clock, sync, &mut following);
                }
            }
            Ok(ToRenderer::LoadSource {
                source,
                settings,
                properties,
                theme_dir,
            }) => {
                pause_level = PauseLevel::from(settings.pause);
                let volume_changed = played.1.volume != settings.volume;
                let loaded = load_in_place(&mut played, &source, &settings, || {
                    switch_source(&source, &settings, engine, sync, &mut following)
                });
                match loaded {
                    Ok(LoadOutcome::AlreadyPlaying) => {
                        // Only the property set differs (a working copy appeared between the Hello and the catch-up): the
                        // video goes on from where it is and the set below is applied (WR-27).
                        tracing::info!("the source already plays, only its property set is applied");
                        // A volume that differs from the one in force is applied live: a reload is not needed for it (WR-31).
                        // A controller that carries the volume is told below for every LoadSource.
                        if volume_changed && !audio.is_some_and(AudioController::controls_engine) {
                            apply_volume(engine, sync, audio, settings.volume);
                        }
                    }
                    Ok(LoadOutcome::Loaded) => {}
                    Err(error) => {
                        // The supervisor and its restart budget take over, as for any failed start (Phase 2 D-13). An engine
                        // that cannot load in place (CEF, WebView2) ends up here for the source it already plays with other
                        // settings too: the respawn plays the stored assignment, so the page never keeps the old settings
                        // (WR-29).
                        tracing::error!(%error, "the new source cannot be loaded, the renderer exits as a failed start");
                        report_failure(
                            connection,
                            format!("the new video could not be loaded: {error}"),
                            CHECK_THE_LOG,
                        );
                        sync.start_failed.store(true, Ordering::SeqCst);
                        proxy.quit();
                        return;
                    }
                }
                // A controller that carries the volume (a web engine, libVLC) learns the new source's wallpaper volume.
                if let Some(audio) = audio.filter(|audio| audio.controls_engine()) {
                    audio.set_global(settings.volume);
                }
                // libVLC's set carries the volume and mute as the controller's level (the audio sessions on Windows, the player's
                // own volume on macOS): the new theme's values replace the old ones before the engine takes the picture
                // controls, so the level follows at once and no session is muted (D-045).
                if let Some(audio) = audio.filter(|audio| audio.engine_set()) {
                    let set = sucrose_engine_vlc::properties::start_set(
                        properties.as_deref().map(Path::new),
                        Path::new(&theme_dir),
                    );
                    let (volume, muted) = sucrose_engine_vlc::properties::level_values(&set);
                    audio.replace_set_levels(SucroseLevels { volume, muted });
                }
                // The new theme's property set replaces the old one in the running engine, without a restart (D-31 gap 2).
                // The paths are logged by the engine's own lines, never a value.
                match engine.apply_theme_set(properties.as_deref().map(Path::new), Path::new(&theme_dir)) {
                    Ok(()) => {}
                    Err(EngineError::Unsupported { .. }) => tracing::debug!("no property set to apply"),
                    Err(error) => tracing::warn!(%error, "the new theme's property set could not be applied"),
                }
            }
            // Loop Mode: the follower's wrap detection and the engine follow at once (PLAY-01).
            Ok(ToRenderer::SetLoop(looping)) => {
                sync.looping.store(looping, Ordering::SeqCst);
                match engine.set_loop(looping) {
                    Ok(()) => tracing::info!(looping, "loop changed"),
                    Err(error) => tracing::warn!(%error, looping, "cannot change the loop mode"),
                }
            }
            // Shuffle Mode: only a web page has a call for it; the other engines ignore it.
            Ok(ToRenderer::SetShuffle(shuffle)) => {
                engine.set_shuffle(shuffle);
                tracing::info!(shuffle, "shuffle changed");
            }
            // Stretch Mode: the engine refits its content on the same surface (DESK-05). An engine that does not stretch
            // (YouTube, URL and Web pages) accepts the call and keeps its page.
            Ok(ToRenderer::SetStretch(stretch)) => match engine.set_stretch(stretch) {
                Ok(()) => tracing::info!(?stretch, "stretch changed"),
                Err(error) => tracing::warn!(%error, ?stretch, "cannot change the stretch mode"),
            },
            // The group grew or its pause ended: the engine counts its content position from the new instant (D-043).
            Ok(ToRenderer::TimeBase { epoch_unix_ms }) => {
                engine.set_time_base(epoch_unix_ms);
                tracing::info!(epoch_unix_ms, "time base changed");
            }
            // A property changed in the editor (PROP-02). The key is logged, the control never: a passwordbox holds a secret.
            Ok(ToRenderer::ApplyProperty { key, control }) => {
                // The Sucrose set is the audio controller's: the page is never told (D-06). libVLC's set is shared: the
                // controller carries `volume` and `mute` (on the sessions; on macOS as the player's volume and track mute),
                // the player takes the rest.
                if let Some(audio) = audio.filter(|audio| audio.has_set()) {
                    if audio.apply_change(&key, &control) {
                        tracing::info!(key = %key, "property applied");
                    } else if audio.engine_set() {
                        match engine.apply_property(&key, &control) {
                            Ok(()) => tracing::info!(key = %key, "property applied"),
                            Err(error) => tracing::info!(key = %key, %error, "property not applied"),
                        }
                    } else {
                        tracing::info!(key = %key, "property not applied");
                    }
                } else {
                    match engine.apply_property(&key, &control) {
                        Ok(()) => tracing::info!(key = %key, "property applied"),
                        Err(error) => tracing::info!(key = %key, %error, "property not applied"),
                    }
                }
            }
            // A second assignment is not part of this plan; later plans act on it.
            Ok(ToRenderer::Assign(_)) => tracing::warn!("ignoring an unexpected second assignment"),
            Err(IpcError::Closed) => {
                tracing::info!("the service closed the connection");
                return;
            }
            Err(error) => {
                tracing::warn!(%error, "the service channel failed");
                return;
            }
        }
    }
}

/// What a renderer plays and how: the first thing `wait_for_close` compares a `LoadSource` with.
struct Played {
    /// The level every pause is carried out at.
    pause_level: PauseLevel,
    /// The file or page the engine plays; never logged.
    source: String,
    /// The settings it plays with.
    settings: PlaybackSettings,
}

/// Whether `next` differs from `played` in a setting an engine can only take by loading the source again (WR-31). The
/// volume and the pause level are not among them: both are applied live, after the load or without one.
fn needs_reload(played: &PlaybackSettings, next: &PlaybackSettings) -> bool {
    played.looping != next.looping
        || played.stretch != next.stretch
        || played.hardware_decoding != next.hardware_decoding
}

/// Whether a `LoadSource` names what the engine already plays in a way that needs no load: then only its property set,
/// volume and pause level are new.
fn is_playing(played: &(String, PlaybackSettings), source: &str, settings: &PlaybackSettings) -> bool {
    played.0 == source && !needs_reload(&played.1, settings)
}

/// Sets the volume the user hears: a web engine's is the audio controller's (it tells the engine what the user hears,
/// D-045), any other engine takes it directly.
fn apply_volume(engine: &dyn Engine, sync: &SyncState, audio: Option<&AudioController>, volume: u8) {
    sync.volume.store(volume, Ordering::SeqCst);
    if let Some(audio) = audio.filter(|audio| audio.controls_engine()) {
        audio.set_global(volume);
    } else {
        match engine.set_volume(volume) {
            Ok(()) => tracing::info!(volume, "volume changed"),
            Err(error) => tracing::warn!(%error, volume, "cannot change the volume"),
        }
    }
}

/// What a `LoadSource` did to the engine.
#[derive(Debug, PartialEq, Eq)]
enum LoadOutcome {
    /// The engine already plays the source with these settings: nothing was loaded.
    AlreadyPlaying,
    /// `load` ran and the engine plays the source with the settings now.
    Loaded,
}

/// Carries out a `LoadSource` on the engine through `load`, which is not called when the same source already plays with
/// the same loading settings. `played` follows a load that worked and the settings of an already playing source. A failure, including an engine that cannot load in place
/// (CEF, WebView2) being told to apply other settings to the page it shows, is returned as it is: the renderer then exits
/// as a failed start and the respawn plays the stored assignment with its settings (WR-29).
fn load_in_place(
    played: &mut (String, PlaybackSettings),
    source: &str,
    settings: &PlaybackSettings,
    load: impl FnOnce() -> Result<(), EngineError>,
) -> Result<LoadOutcome, EngineError> {
    if is_playing(played, source, settings) {
        // The volume and pause level of the new settings are applied by the caller; `played` holds the values in force.
        played.1 = *settings;
        return Ok(LoadOutcome::AlreadyPlaying);
    }
    load()?;
    *played = (source.to_owned(), *settings);
    Ok(LoadOutcome::Loaded)
}

/// Plays `source` on the running player instead of the current file (D-26): the renderer, its surface and its
/// connection stay. The follower's controller starts afresh (its drift belongs to the old file), the speed goes back
/// to normal, and the clock thread is told to announce the new file's first frame. The path is not logged.
fn switch_source(
    source: &str,
    settings: &PlaybackSettings,
    engine: &dyn Engine,
    sync: &SyncState,
    following: &mut FollowState,
) -> Result<(), EngineError> {
    // The audio switch the role chose (aid) is a player option and carries over to the next file by itself; only a
    // speed the drift correction left behind has to be put back.
    if let Some(clock) = engine.clock()
        && let Err(error) = clock.set_speed(1.0)
    {
        tracing::warn!(%error, "cannot restore the normal speed for the new source");
    }
    engine.load_source(Path::new(source), settings)?;
    sync.volume.store(settings.volume, Ordering::SeqCst);
    sync.looping.store(settings.looping, Ordering::SeqCst);
    *following = FollowState::default();
    following.reset(1.0);
    sync.reloaded.store(true, Ordering::SeqCst);
    tracing::info!("source loaded");
    Ok(())
}

/// Takes on the role the service chose: the master plays the audio at the configured volume and publishes its clock,
/// a follower plays none (D-02).
fn apply_role(role: Role, engine: &dyn Engine, sync: &SyncState, controlled: bool) {
    let master = role == Role::Master;
    sync.master.store(master, Ordering::SeqCst);
    if let Err(error) = engine.set_audio(master) {
        tracing::warn!(%error, ?role, "cannot switch the audio for the new role");
    }
    if master {
        // A promoted follower may be running at a corrected speed; the clock itself plays at normal speed.
        if let Some(clock) = engine.clock()
            && let Err(error) = clock.set_speed(1.0)
        {
            tracing::warn!(%error, "cannot restore the normal speed for the master");
        }
        // A web engine's volume stays with the audio controller, which the role change reaches next.
        let volume = sync.volume.load(Ordering::SeqCst);
        if !controlled && let Err(error) = engine.set_volume(volume) {
            tracing::warn!(%error, volume, "cannot set the master's volume");
        }
        // Followers should not wait a whole period for the first reading of a new master.
        sync.kick.store(true, Ordering::SeqCst);
    }
    tracing::info!(?role, "role");
}

/// How many clock ticks a follower's drift summary covers: about 30 s, as the master ticks once per second.
const SUMMARY_TICKS: u32 = 30;

/// A follower's controller with what it knows about the video it follows.
#[derive(Debug, Default)]
struct FollowState {
    follower: Follower,
    /// One frame of the video in seconds: the container's value is read once, an estimate is read again.
    frame_s: Option<f64>,
    /// Whether `frame_s` came from the container's frame rate and so cannot change; an estimate or the default is
    /// read again on the next readings.
    frame_final: bool,
    /// Ticks followed since the last drift summary was logged.
    ticks_since_summary: u32,
}

impl FollowState {
    /// A new role starts the controller afresh at the speed the player really runs at; the video, and so its
    /// frame period, stays the same.
    fn reset(&mut self, speed: f64) {
        self.follower = Follower::at_speed(speed);
        self.ticks_since_summary = 0;
    }
}

/// The frame period for this follower: the container's once known, else the best current guess, read again on each
/// reading and logged when it changes.
fn current_frame_period(clock: &dyn EngineClock, state: &mut FollowState) -> f64 {
    if let (true, Some(period)) = (state.frame_final, state.frame_s) {
        return period;
    }
    let (period, is_final) = clock.frame_period();
    if state.frame_s.is_none_or(|known| (known - period).abs() > known * 0.01) {
        tracing::info!(frame_period_s = period, is_final, "frame period");
    }
    state.frame_s = Some(period);
    state.frame_final = is_final;
    period
}

/// Corrects this follower's drift against the master's `tick` and logs its drift summary every [SUMMARY_TICKS].
fn follow_clock(tick: &ClockTick, clock: &dyn EngineClock, sync: &SyncState, state: &mut FollowState) {
    // A paused follower (the fullscreen rule on this monitor alone) has nothing to correct until it plays again; the
    // next reading after that realigns it.
    // Before its first frame this player has no position to compare either.
    if sync.master.load(Ordering::SeqCst) || clock.is_paused() || !clock.has_started() {
        return;
    }
    let Some(local) = clock.position_s() else {
        return;
    };
    let duration = if sync.looping.load(Ordering::SeqCst) {
        clock.duration_s()
    } else {
        None
    };
    let frame_s = current_frame_period(clock, state);
    let now_ns = monotonic_ns();
    let action = state.follower.step(tick, now_ns, local, duration, frame_s);
    let applied = match action {
        SyncAction::None => Ok(()),
        SyncAction::Speed(speed) => {
            tracing::debug!(
                speed,
                drift_s = drift_s(tick, now_ns, local, duration),
                "follower speed"
            );
            let result = clock.set_speed(speed);
            if result.is_err() {
                // The controller must not take the speed for sent: the next reading sends it again.
                state.follower.speed_failed(clock.speed());
            }
            result
        }
        SyncAction::Seek(position) => {
            tracing::info!(local, position, "drift beyond half a second, seeking");
            clock.seek_exact(position)
        }
    };
    if let Err(error) = applied {
        tracing::warn!(%error, ?action, "cannot correct the drift");
    }
    state.ticks_since_summary += 1;
    if state.ticks_since_summary >= SUMMARY_TICKS {
        state.ticks_since_summary = 0;
        if let Some(summary) = state.follower.take_summary() {
            tracing::info!(
                ticks = summary.ticks,
                mean_drift_frames = summary.mean_abs_s / frame_s,
                max_drift_frames = summary.max_abs_s / frame_s,
                speed_changes = summary.speed_changes,
                seeks = summary.seeks,
                "follower drift summary"
            );
        }
    }
}

/// One reading of this player's clock, or None while it has no position yet or the OS clock fails.
fn read_tick(clock: &dyn EngineClock) -> Option<ClockTick> {
    let position_s = clock.position_s()?;
    let stamp_ns = monotonic_ns();
    (stamp_ns > 0).then(|| ClockTick {
        position_s,
        stamp_ns,
        speed: clock.speed(),
        paused: clock.is_paused(),
        loop_gen: clock.loop_gen(),
    })
}

/// Tells the service that this renderer shows its first frame. A failed send only delays the tooltip and the master
/// election, so it is logged and nothing else.
fn tell_playing(connection: &mut Connection) {
    if let Err(error) = connection.send(&ToService::Playing) {
        tracing::warn!(%error, "cannot tell the service that the wallpaper is playing");
    }
}

/// Tells the service which system data groups the page needs (D-24). A failed send only means the page gets no data,
/// so it is logged and nothing else.
fn tell_data_wanted(connection: &mut Connection, groups: Vec<DataGroup>) {
    if let Err(error) = connection.send(&ToService::DataWanted(groups)) {
        tracing::warn!(%error, "cannot tell the service which data the page needs");
    }
}

/// Tells the service once that the first frame is shown (the service elects the master only among such renderers),
/// then publishes the master's clock about once per period, and at once after a seek, loop wrap, pause, resume or a
/// promotion. Does nothing while this renderer is a follower or has not shown its first frame. When the video cannot
/// be played it reports that, stops the message loop through `proxy` and ends. Runs until `stop` is set.
fn publish_clock(
    mut connection: Connection,
    engine: &dyn Engine,
    sync: &SyncState,
    stop: &AtomicBool,
    proxy: &LoopProxy,
    heavy: &Heavy,
) {
    let Some(clock) = engine.clock() else {
        return;
    };
    let mut last = Instant::now();
    let mut sent_once = false;
    let mut announced = false;
    while !stop.load(Ordering::SeqCst) {
        // A new source: its first frame is announced again, and the master's clock starts afresh with it.
        if sync.reloaded.swap(false, Ordering::SeqCst) {
            announced = false;
            sent_once = false;
        }
        let mut due = sync.kick.swap(false, Ordering::SeqCst);
        if clock.wait_event(CLOCK_POLL) {
            due = true;
        }
        // A file that mpv cannot open or decode never shows a frame: say why and end the renderer, so that the
        // tray does not wait for a wallpaper that will not come (the restart budget applies like any failed start).
        if let Some(error) = clock.start_failure() {
            tracing::error!(%error, "the video cannot be played");
            report_failure(
                &mut connection,
                format!("the video could not be played: {error}"),
                CHECK_THE_LOG,
            );
            sync.start_failed.store(true, Ordering::SeqCst);
            proxy.quit();
            return;
        }
        // The Started event can come before this thread took the receiver, so the flag is looked at as well.
        if !clock.has_started() {
            continue;
        }
        if !announced {
            tell_playing(&mut connection);
            sync.activity.note(Motion::Shown);
            heavy.first_frame_shown(proxy);
            announced = true;
        }
        if !sync.master.load(Ordering::SeqCst) {
            sent_once = false;
            continue;
        }
        if !(due || !sent_once || last.elapsed() >= CLOCK_PERIOD) {
            continue;
        }
        let Some(tick) = read_tick(clock) else {
            continue;
        };
        if let Err(error) = connection.send(&ToService::Clock(tick)) {
            tracing::warn!(%error, "cannot publish the clock, the service is gone");
            return;
        }
        // About one line a second on the master: where its video is, for a run that is read later.
        tracing::debug!(position_s = tick.position_s, paused = tick.paused, "clock published");
        sent_once = true;
        last = Instant::now();
    }
}

/// Connects to the service, retrying while it starts.
fn connect_with_retry(endpoint: &str) -> Result<Connection, IpcError> {
    let mut attempt = 1;
    loop {
        match connect(endpoint) {
            Ok(connection) => return Ok(connection),
            Err(error) if attempt >= CONNECT_ATTEMPTS => return Err(error),
            Err(error) => {
                tracing::debug!(attempt, %error, "the service is not reachable yet");
                attempt += 1;
                thread::sleep(CONNECT_PAUSE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_webview2_theme_page_applies_its_level_in_the_page_and_cef_and_generated_pages_keep_theirs() {
        assert_eq!(volume_at(EngineId::OsWebView, false, true), VolumeAt::PageScript);
        assert_eq!(volume_at(EngineId::Cef, false, true), VolumeAt::Sessions);
        assert_eq!(volume_at(EngineId::OsWebView, true, true), VolumeAt::GeneratedPage);
        assert_eq!(volume_at(EngineId::Cef, true, true), VolumeAt::GeneratedPage);
    }

    /// The test program runs this test again in a process of its own, in which a minute of sleep stands for an
    /// engine that hangs.
    #[test]
    fn a_renderer_that_does_not_end_is_ended() {
        const CHILD: &str = "SUCROSE_TEST_RENDERER_END";
        if std::env::var_os(CHILD).is_some() {
            end_at_the_latest(Duration::from_millis(50));
            thread::sleep(Duration::from_secs(60));
            return;
        }
        let began = Instant::now();
        let status = std::process::Command::new(std::env::current_exe().expect("the test program"))
            .args(["--exact", "render::tests::a_renderer_that_does_not_end_is_ended"])
            .env(CHILD, "1")
            .output()
            .expect("the test program runs")
            .status;
        assert_eq!(status.code(), Some(i32::from(EXIT_LOOP_FAILED)));
        assert!(began.elapsed() < Duration::from_secs(30), "{:?}", began.elapsed());
    }

    #[test]
    fn the_activity_is_held_only_while_a_wallpaper_moves() {
        let told = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&told);
        let activity = PlayingActivity::new(move |on| seen.lock().expect("the recording lock").push(on));
        let after = |motion: Motion| {
            activity.note(motion);
            told.lock().expect("the recording lock").last().copied()
        };

        // A rule that holds before the first frame: nothing moves when the frame comes, until the resume.
        assert_eq!(after(Motion::Paused), Some(false));
        assert_eq!(after(Motion::Shown), Some(false), "a paused wallpaper");
        assert_eq!(after(Motion::Resumed), Some(true));
        assert_eq!(after(Motion::Paused), Some(false));
        // A second pause and a second first frame (a new source) change nothing while the pause holds.
        assert_eq!(after(Motion::Paused), Some(false));
        assert_eq!(after(Motion::Shown), Some(false));
        assert_eq!(after(Motion::Resumed), Some(true));
        assert_eq!(after(Motion::Ended), Some(false));
        assert_eq!(after(Motion::Resumed), Some(false), "an ended renderer");

        // Without a pause the first frame is all it takes, and a resume before it takes nothing.
        let mut moving = Moving::default();
        moving.note(Motion::Resumed);
        assert!(!moving.moves(), "no frame yet");
        moving.note(Motion::Shown);
        assert!(moving.moves());
    }

    #[test]
    fn a_web_page_takes_its_level_in_the_page_where_sessions_have_none() {
        for has_sessions in [false, true] {
            let theme = if has_sessions {
                VolumeAt::Sessions
            } else {
                VolumeAt::PageScript
            };
            assert_eq!(volume_at(EngineId::Cef, false, has_sessions), theme);
            assert_eq!(
                volume_at(EngineId::OsWebView, false, has_sessions),
                VolumeAt::PageScript
            );
            for id in [EngineId::Cef, EngineId::OsWebView] {
                assert_eq!(volume_at(id, true, has_sessions), VolumeAt::GeneratedPage);
            }
        }
    }

    #[test]
    fn an_engine_is_told_the_picture_its_view_holds_and_not_the_part_the_surface_shows() {
        // Two displays of 1920x1080 side by side, the second one's surface.
        let part = rect_px([1920, 0, 3840, 1080]);
        let picture = rect_px([0, 0, 3840, 1080]);

        assert_eq!(view_rect(part, Some(picture)), [0, 0, 3840, 1080]);
        assert_eq!(view_rect(part, None), [1920, 0, 3840, 1080]);
    }

    fn audio_text() -> String {
        r#"{"State":true,"Title":"Song","Data":[0.5],"ThumbnailString":"","PlaybackState":"Playing"}"#.to_owned()
    }

    fn send_art(art: &mut Art, id: u32, text: &str) {
        for message in sucrose_ipc::blob::chunks(id, text.as_bytes()) {
            if let ToRenderer::Blob { id, seq, total, bytes } = message {
                art.blob(id, seq, total, &bytes);
            }
        }
    }

    #[test]
    fn the_newest_art_goes_into_the_audio_group_in_place_and_nothing_else_changes() {
        let mut art = Art::default();
        send_art(&mut art, 1, "QUJD");
        let data = vec![
            (DataGroup::Date, "{\"State\":true}".to_owned()),
            (DataGroup::Audio, audio_text()),
        ];

        let merged = art.merge(data);

        assert_eq!(merged[0], (DataGroup::Date, "{\"State\":true}".to_owned()));
        assert_eq!(
            merged[1].1,
            r#"{"State":true,"Title":"Song","Data":[0.5],"ThumbnailString":"QUJD","PlaybackState":"Playing"}"#
        );
    }

    #[test]
    fn without_art_a_snapshot_is_handed_on_as_it_came() {
        let art = Art::default();

        assert_eq!(
            art.merge(vec![(DataGroup::Audio, audio_text())]),
            vec![(DataGroup::Audio, audio_text())]
        );
    }

    #[test]
    fn art_bigger_than_one_frame_is_put_back_together_and_a_newer_one_replaces_it() {
        let mut art = Art::default();
        let big = "A".repeat(150 * 1024);

        send_art(&mut art, 1, &big);
        assert_eq!(art.text.len(), big.len());
        send_art(&mut art, 2, "newer");

        assert_eq!(art.text, "newer");
        let merged = art.merge(vec![(DataGroup::Audio, audio_text())]);
        assert!(merged[0].1.contains("\"ThumbnailString\":\"newer\""));
    }

    #[test]
    fn an_empty_art_clears_the_previous_one() {
        let mut art = Art::default();
        send_art(&mut art, 1, "QUJD");

        send_art(&mut art, 2, "");

        assert!(art.text.is_empty());
        assert_eq!(art.merge(vec![(DataGroup::Audio, audio_text())])[0].1, audio_text());
    }

    #[test]
    fn a_chunk_set_with_a_wrong_order_keeps_the_art_that_was_there() {
        let mut art = Art::default();
        send_art(&mut art, 1, "QUJD");

        // Chunk 1 of 2 without chunk 0.
        art.blob(2, 1, 2, b"zz");

        assert_eq!(art.text, "QUJD");
    }

    #[test]
    fn a_missing_engine_exits_with_code_2() {
        let error = EngineError::Missing {
            reason: "libmpv was not found.".to_owned(),
            hint: "Reinstall Sucrose.".to_owned(),
        };

        let (reason, hint, code) = engine_failure(&error);

        assert_eq!(code, EXIT_ENGINE_MISSING);
        assert_eq!(code, 2);
        assert_eq!(reason, "libmpv was not found.");
        assert_eq!(hint, "Reinstall Sucrose.");
    }

    #[test]
    fn a_failed_start_exits_with_code_4_and_points_to_the_log() {
        let error = EngineError::Start {
            reason: "the player could not be created".to_owned(),
        };

        let (reason, hint, code) = engine_failure(&error);

        assert_eq!(code, EXIT_START_FAILURE);
        assert_eq!(code, 4);
        assert!(!reason.is_empty());
        assert_eq!(hint, CHECK_THE_LOG);
    }

    #[test]
    fn an_engine_the_build_does_not_contain_is_refused_with_a_hint_to_the_settings() {
        let (reason, hint, code) = engine_failure(&EngineError::Unsupported {
            what: "The Example engine".to_owned(),
        });

        assert_eq!(code, EXIT_START_FAILURE);
        assert!(reason.contains("Example"), "{reason}");
        assert!(hint.contains("Wallpaper settings"), "{hint}");
    }

    #[test]
    fn a_connection_closed_before_the_assignment_is_an_error_not_a_clean_stop() {
        let error = judge_hello_reply(Err(IpcError::Closed)).expect_err("a refused Hello must not exit with code 0");

        assert!(error.to_string().contains("before it assigned"), "{error}");
    }

    #[test]
    fn close_stops_the_renderer_and_a_control_message_waits_on() {
        assert!(matches!(judge_hello_reply(Ok(ToRenderer::Close)), Ok(HelloReply::Stop)));
        assert!(matches!(
            judge_hello_reply(Ok(ToRenderer::Pause(true))),
            Ok(HelloReply::Skip)
        ));
    }

    #[test]
    fn a_loop_or_shuffle_change_before_the_assignment_waits_on_like_any_control_message() {
        for message in [
            ToRenderer::SetLoop(false),
            ToRenderer::SetShuffle(true),
            ToRenderer::SetStretch(sucrose_core::settings::Stretch::Fill),
        ] {
            assert!(matches!(judge_hello_reply(Ok(message)), Ok(HelloReply::Skip)));
        }
    }

    fn played(source: &str) -> (String, PlaybackSettings) {
        (source.to_owned(), PlaybackSettings::default())
    }

    /// WR-27: a LoadSource for the video that plays with the same settings only brings a property set.
    #[test]
    fn a_load_source_for_what_plays_is_not_a_reload() {
        let playing = played("C:/clip.mp4");
        assert!(is_playing(&playing, "C:/clip.mp4", &PlaybackSettings::default()));
        assert!(!is_playing(&playing, "C:/other.mp4", &PlaybackSettings::default()));
        let quieter = PlaybackSettings {
            looping: false,
            ..PlaybackSettings::default()
        };
        assert!(
            !is_playing(&playing, "C:/clip.mp4", &quieter),
            "other settings are a reload"
        );
    }

    fn unsupported() -> Result<(), EngineError> {
        Err(EngineError::Unsupported {
            what: "Showing another page".to_owned(),
        })
    }

    /// WR-29: a web engine told to play the page it shows with other settings fails (the renderer restarts and plays the
    /// stored assignment); it never keeps the old settings silently, and `played` stays what the page really plays.
    #[test]
    fn a_web_engine_told_other_settings_for_its_page_fails_and_keeps_what_it_plays() {
        let mut playing = played("C:/page/index.html");
        let other = PlaybackSettings {
            looping: false,
            ..PlaybackSettings::default()
        };
        let outcome = load_in_place(&mut playing, "C:/page/index.html", &other, unsupported);
        assert!(matches!(outcome, Err(EngineError::Unsupported { .. })));
        assert_eq!(playing, played("C:/page/index.html"));
    }

    /// WR-27: the same source with the same settings is not loaded (a property set alone never restarts anything).
    #[test]
    fn the_same_source_with_the_same_settings_loads_nothing() {
        let mut playing = played("C:/page/index.html");
        let outcome = load_in_place(&mut playing, "C:/page/index.html", &PlaybackSettings::default(), || {
            panic!("an engine that plays the source is not told to load it")
        });
        assert_eq!(outcome.ok(), Some(LoadOutcome::AlreadyPlaying));
    }

    /// WR-31: a volume-only or pause-only difference is not a reload (a web engine cannot load in place and would fail
    /// the start); `played` follows the values in force.
    #[test]
    fn a_volume_or_pause_difference_alone_loads_nothing_and_is_remembered() {
        for other in [
            PlaybackSettings {
                volume: 20,
                ..PlaybackSettings::default()
            },
            PlaybackSettings {
                pause: sucrose_core::settings::PauseKind::Heavy,
                ..PlaybackSettings::default()
            },
            PlaybackSettings {
                volume: 0,
                pause: sucrose_core::settings::PauseKind::Heavy,
                ..PlaybackSettings::default()
            },
        ] {
            let mut playing = played("C:/page/index.html");
            assert!(is_playing(&playing, "C:/page/index.html", &other));
            let outcome = load_in_place(&mut playing, "C:/page/index.html", &other, || {
                panic!("a volume or pause difference needs no load")
            });
            assert_eq!(outcome.ok(), Some(LoadOutcome::AlreadyPlaying));
            assert_eq!(
                playing,
                ("C:/page/index.html".to_owned(), other),
                "the values in force are kept"
            );
        }
    }

    /// WR-31: a looping, stretch or hardware decoding difference is still a reload, for any engine.
    #[test]
    fn a_looping_stretch_or_hardware_decoding_difference_reloads() {
        for other in [
            PlaybackSettings {
                looping: false,
                ..PlaybackSettings::default()
            },
            PlaybackSettings {
                stretch: sucrose_core::settings::Stretch::Fill,
                ..PlaybackSettings::default()
            },
            PlaybackSettings {
                hardware_decoding: false,
                ..PlaybackSettings::default()
            },
            PlaybackSettings {
                volume: 10,
                looping: false,
                ..PlaybackSettings::default()
            },
        ] {
            let mut playing = played("C:/clip.mp4");
            assert!(!is_playing(&playing, "C:/clip.mp4", &other));
            let mut loads = 0;
            let outcome = load_in_place(&mut playing, "C:/clip.mp4", &other, || {
                loads += 1;
                Ok(())
            });
            assert_eq!(outcome.ok(), Some(LoadOutcome::Loaded));
            assert_eq!(loads, 1);
            assert_eq!(playing.1, other);
        }
    }

    #[test]
    fn a_new_source_or_new_settings_load_and_are_remembered_only_when_the_engine_took_them() {
        let mut playing = played("C:/clip.mp4");
        let other = PlaybackSettings {
            looping: false,
            ..PlaybackSettings::default()
        };
        assert_eq!(
            load_in_place(&mut playing, "C:/clip.mp4", &other, || Ok(())).ok(),
            Some(LoadOutcome::Loaded)
        );
        assert_eq!(playing, ("C:/clip.mp4".to_owned(), other));
        assert_eq!(
            load_in_place(&mut playing, "C:/next.mp4", &other, || Ok(())).ok(),
            Some(LoadOutcome::Loaded)
        );
        assert_eq!(playing.0, "C:/next.mp4");
        assert!(load_in_place(&mut playing, "C:/third.mp4", &other, unsupported).is_err());
        assert_eq!(playing.0, "C:/next.mp4", "a failed load changes nothing");
    }

    #[test]
    fn a_new_source_before_the_assignment_waits_on_like_any_control_message() {
        let reply = judge_hello_reply(Ok(ToRenderer::LoadSource {
            source: "C:/clip.mp4".to_owned(),
            properties: None,
            theme_dir: "C:/themes/clip".to_owned(),
            settings: PlaybackSettings::default(),
        }));

        assert!(matches!(reply, Ok(HelloReply::Skip)));
    }
}
