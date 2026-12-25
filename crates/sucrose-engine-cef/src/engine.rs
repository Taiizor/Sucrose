//! CEF behind the [`Engine`] trait. CEF is bound to the thread that owns the desktop surface, so the engine is split in
//! two: [`CefEngine`] is the thread-safe handle the IPC and clock threads call, and it only queues commands and wakes
//! the surface thread; [`CefPump`] owns the CEF host, drains the queue and pumps CEF on the surface thread. No CEF
//! function is called from another thread.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use crossbeam_channel::{Receiver, Sender, TrySendError, bounded};
use sucrose_core::{
    compatible::{CompatibleKey, DataGroup},
    settings::Stretch,
    theme::WallpaperType,
};
use sucrose_engine::{
    PauseLevel,
    engine::{Engine, EngineClock, EngineError, Started, SurfacePump},
};
use sucrose_engine_web::{
    args::{self, SucroseInputs, WebEngine},
    js,
    moves::MoveSlot,
    origin,
    page::{self, Complaints, PageKind, PageState},
    pages::{self, GeneratedPage},
    pause::{PauseState, Step},
    profile::{self, ProfileKind, ProfileLease},
};
use sucrose_ipc::protocol::{Assignment, PlaybackSettings, WebOptions};
use sucrose_platform::{
    LoopTimers,
    input::{InputEvent, focus_click_messages, key_message, mouse_message},
};

use crate::browser::{CefError, CefHost, CefStart, Freeze, Repainted};

/// The timer id of the CEF message pump (D-036): the only timer a CEF renderer sets, armed with the delay
/// [`CefHost::do_work`] returns after each pump call.
pub const CEF_PUMP_TIMER: u32 = 1;

/// How many commands may wait for the surface thread. A full queue drops the newest command and logs it, so the IPC
/// thread never blocks (T-04-13); the engine's state values below always hold the latest of each.
const QUEUE_CAPACITY: usize = 64;

/// What the renderer gives the engine of the surface thread it runs on: it moved to `sucrose_engine` so every engine that
/// runs on the surface thread takes the same hooks.
pub use sucrose_engine::engine::SurfaceHooks;

/// A command the IPC threads queue for the surface thread.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Command {
    Pause {
        paused: bool,
        level: PauseLevel,
    },
    Volume(u8),
    /// Whether this renderer plays the sound changed (D-02): a generated page is told the level it plays at.
    Audio(bool),
    /// The page is muted or unmuted with CEF's own per-page mute (PLAY-02, D-045).
    PageMute(bool),
    Loop(bool),
    /// The value of the `ShuffleMode` call changed (PLAY-01).
    Shuffle(bool),
    Stretch(Stretch),
    /// The shared time base of the theme group arrived or moved (D-043): a generated page is told the epoch.
    TimeBase(u64),
    /// Show DevTools: the Portal's Open DevTools button (D-13).
    OpenDevTools,
    /// A data snapshot arrived: run the templates with the newest values (kept in the [`PageState`]).
    Data,
    /// A property changed in the editor: the changes wait in [`PageState::take_properties`], one marker per change. The marker
    /// carries nothing because a control can hold a password and a command is logged.
    Property,
    /// A mouse move is waiting in [`State::moves`]; one marker covers a whole burst of consecutive moves.
    MouseMove,
    /// A button, wheel or key event to hand to the page.
    Input(InputEvent),
}

/// What the engine of a renderer keeps: the page state both web engines share and the newest mouse move not yet
/// handed to the page.
#[derive(Debug)]
struct State {
    /// The newest value of each setting and system data group, for the page calls and for anyone asking what the engine
    /// was told.
    page: PageState,
    /// The newest mouse move not yet handed to the page: a mouse moves a thousand times a second, so moves are
    /// coalesced here instead of filling the command queue.
    moves: MoveSlot<InputEvent>,
}

impl State {
    /// The state a renderer starts with: not paused, the playback settings and the web options of its assignment.
    fn new(settings: &PlaybackSettings, web: &WebOptions, working_copy: Option<PathBuf>) -> Self {
        Self {
            page: PageState::new(
                false,
                settings.volume,
                settings.looping,
                web.shuffle,
                settings.stretch,
                web.theme_type.clone(),
            )
            .with_working_copy(working_copy),
            moves: MoveSlot::default(),
        }
    }
}

/// The thread-safe handle of a CEF renderer.
pub struct CefEngine {
    commands: Sender<Command>,
    /// Wakes the surface thread's message loop; callable from any thread.
    wake: Arc<dyn Fn() + Send + Sync>,
    state: Arc<State>,
    /// Whether the page takes forwarded input: a Web or Url page does, a generated Gif, Video or YouTube page does not.
    takes_input: bool,
    /// Whether the page has a property listener: every page but a Url page does (PROP-02).
    has_listener: bool,
    /// Whether the page shows a picture again after the latest Heavy resume (D-044), as the browser host marks it.
    repainted: Arc<Repainted>,
}

impl std::fmt::Debug for CefEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CefEngine")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// The surface-thread half of a CEF renderer: owns the browser and is the only thing that calls CEF.
pub struct CefPump {
    host: CefHost,
    commands: Receiver<Command>,
    timers: LoopTimers,
    state: Arc<State>,
    theme_dir: PathBuf,
    /// The generated page this renderer shows (a Gif, Video or YouTube theme), `None` for a theme's own page.
    generated: Option<GeneratedPage>,
    /// Whether this renderer shows the address of a Url theme: such a page gets no compatible calls and no data.
    url_page: bool,
    /// The non-empty templates of the theme, read when the first snapshot arrives.
    templates: Option<Vec<(CompatibleKey, String)>>,
    /// The left and top of the page on the virtual screen, which are the surface's, or those of the picture the surface shows
    /// a part of (D-075): forwarded positions are made relative to it.
    origin: (i32, i32),
    /// What the page shows, for the listener of its property changes.
    page_kind: PageKind,
    /// The `PropertyListener` format of the working copy, the theme's own file or the built-in set, read when the first
    /// change arrives.
    listener: Option<String>,
    /// Whether the page is paused or held, and what waited for the resume (PERF-01, PLAY-05).
    pause: PauseState,
}

/// Why CEF did not start, as the engine failure the renderer reports.
fn start_failure(error: &CefError) -> EngineError {
    match error {
        CefError::Load(_) => EngineError::Missing {
            reason: "CEF was not found.".to_owned(),
            hint: "The CEF files are missing or can't be loaded. Reinstall Sucrose to repair them.".to_owned(),
        },
        other => EngineError::Start {
            reason: other.to_string(),
        },
    }
}

/// The engine name of CEF's web data folders (`<data_dir>/Web/Cef`, D-35) and of its profile lock.
const PROFILE_ENGINE: &str = "Cef";

/// The profile this renderer runs on (D-33, D-040): the persistent `<data_dir>/Web/Cef` when the service told this
/// renderer (the primary monitor's) to ask for it and no other running CEF renderer holds it, otherwise an emptied
/// ephemeral folder of this slot. A failure to get any folder is logged and leaves the
/// renderer on in-memory caches, so the wallpaper still plays; it just keeps nothing.
fn acquire_profile(slot: u8, monitor: &str, wanted: ProfileKind) -> Option<Arc<ProfileLease>> {
    let web = sucrose_core::paths::web_dir()?;
    let ephemeral = sucrose_core::paths::cache_dir()?.join("WebEphemeral");
    match profile::acquire(&web, PROFILE_ENGINE, &ephemeral, slot, wanted, profile::START_WAIT) {
        Ok(lease) => {
            tracing::info!(
                kind = ?lease.kind,
                wanted = ?wanted,
                monitor,
                engine = PROFILE_ENGINE,
                path = ?lease.path,
                slot,
                "web profile"
            );
            if wanted == ProfileKind::Persistent && lease.kind == ProfileKind::Ephemeral {
                tracing::info!(
                    slot,
                    monitor,
                    "the persistent web profile is still held by another renderer, so this page keeps nothing across runs"
                );
            }
            Some(Arc::new(lease))
        }
        Err(error) => {
            tracing::warn!(%error, engine = PROFILE_ENGINE, slot, "no web profile folder; the page keeps nothing");
            None
        }
    }
}

/// The debugging port of the renderer of `slot`: the configured `DeveloperPort` plus the slot, so two renderers never
/// bind the same port (Pitfall 11). A port outside the range CEF accepts is logged and left off, never wrapped around.
fn debugging_port(developer_port: u16, slot: u8) -> Option<u16> {
    match args::debugging_port(developer_port, slot) {
        Ok(port) => port,
        Err(error) => {
            tracing::warn!(%error, slot, "no remote debugging port for this renderer");
            None
        }
    }
}

/// The level a theme's own page (Web or Url) applies to its sound itself, for [`CefStart::page_volume`]: the one it
/// starts with where the system has no volume per process (`sessions_carry_it` false, macOS). `None` where the audio
/// sessions carry the level, and for a generated page, which applies the volume itself (D-045).
fn page_volume(sessions_carry_it: bool, generated: bool, level: u8) -> Option<u8> {
    (!sessions_carry_it && !generated).then_some(level.min(100))
}

/// Starts CEF on the calling thread, which must be the one that owns the surface `wid` and runs its message loop,
/// showing the page of the assignment. Returns the thread-safe handle and the pump the loop drives.
pub fn start(wid: u64, assignment: &Assignment, hooks: SurfaceHooks) -> Result<Started, EngineError> {
    let SurfaceHooks {
        proxy,
        timers,
        on_playing,
        on_data_wanted,
    } = hooks;
    let told = AtomicBool::new(false);
    let asked = AtomicBool::new(false);
    let complaints = Complaints::default();
    let wake_proxy = proxy.clone();
    let engine_proxy = proxy;
    let theme_dir = PathBuf::from(&assignment.theme_dir);
    let calls_dir = theme_dir.clone();
    let wanted_dir = theme_dir.clone();
    let web = &assignment.web;
    let state = Arc::new(State::new(
        &assignment.settings,
        web,
        assignment.properties.as_ref().map(PathBuf::from),
    ));
    let calls_state = Arc::clone(&state);
    let generated = GeneratedPage::for_kind(assignment.kind);
    let page_kind = PageKind::for_wallpaper(assignment.kind, WebEngine::Cef);
    let url_page = assignment.kind == WallpaperType::Url;
    let debugging_port = debugging_port(web.developer_port, assignment.slot);
    if let Some(port) = debugging_port {
        tracing::info!(port, slot = assignment.slot, "remote debugging");
    }
    let start = CefStart {
        log_file: sucrose_core::paths::log_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join(format!("CefRenderer-{}.log", assignment.slot)),
        subprocess_path: std::env::current_exe().map_err(|error| EngineError::Start {
            reason: format!("cannot find this program's path: {error}"),
        })?,
        wake: Arc::new(move || wake_proxy.wake()),
        roots: [
            Some(theme_dir.clone()),
            sucrose_core::paths::cache_dir().map(|dir| dir.join("Content")),
        ]
        .into_iter()
        .flatten()
        .collect(),
        page_calls: Arc::new(move |_url, status| {
            page::page_calls(page_kind, &calls_dir, status, &calls_state.page, &complaints)
        }),
        // The first finished main-frame load is the first frame the user can see.
        on_loaded: Arc::new(move |_url, status| {
            if !told.swap(true, Ordering::SeqCst) {
                on_playing();
            }
            // Once per renderer, after the page and its calls: a reload keeps the data it already asked for.
            if status == 200 && !asked.swap(true, Ordering::SeqCst) {
                // Only a Web theme's own page asks for system data: a generated page and a URL page ask for none.
                let groups = if page_kind.is_theme() {
                    page::wanted_groups(&wanted_dir, status)
                } else {
                    Vec::new()
                };
                if !groups.is_empty() {
                    tracing::info!(groups = ?groups, "data wanted");
                    on_data_wanted(groups);
                }
            }
        }),
        profile: acquire_profile(assignment.slot, &assignment.monitor, assignment.web_profile),
        allow_invalid_certificates: web.allow_invalid_certificates,
        arguments: web.arguments.clone(),
        sucrose: SucroseInputs {
            hardware_acceleration: web.hardware_acceleration,
            debugging_port,
            windows_build: sucrose_platform::os_build(),
            engine: WebEngine::Cef,
            webview_smartscreen: web.webview_smartscreen,
            mac: sucrose_platform::current().name() == "macos",
        },
        developer_mode: web.developer_mode,
        user_agent: web.user_agent.clone(),
        document_start_script: page::document_start_script(page_kind, assignment.time_base),
        page_volume: page_volume(
            sucrose_platform::current().capabilities().audio_session_volume,
            generated.is_some(),
            assignment.settings.volume,
        ),
    };
    // The page comes from the virtual origin (D-14): the theme folder first, then the generated content. A Gif, Video
    // or YouTube theme plays through a generated page that is written into the content folder.
    let url = if url_page {
        // A Url theme navigates straight to its address, which the theme gate verified (http or https only).
        assignment.source.clone()
    } else {
        match pages::prepare(assignment.kind, &theme_dir, &assignment.source) {
            Ok(Some(url)) => url,
            Ok(None) => origin::page_url(&theme_dir, &assignment.source),
            Err(error) => {
                tracing::error!(%error, kind = ?assignment.kind, "cannot prepare the generated page");
                return Err(EngineError::Start {
                    reason: error.to_string(),
                });
            }
        }
    };
    let view = assignment.view_rect();
    let host = CefHost::start(wid, view, &url, &start).map_err(|error| {
        tracing::error!(%error, "cannot start CEF");
        start_failure(&error)
    })?;
    timers.set(CEF_PUMP_TIMER, host.do_work());

    let (sender, receiver) = bounded(QUEUE_CAPACITY);
    Ok(Started {
        engine: Arc::new(CefEngine {
            commands: sender,
            wake: Arc::new(move || engine_proxy.wake()),
            state: Arc::clone(&state),
            takes_input: page_kind.takes_input(),
            has_listener: !url_page,
            repainted: host.repainted(),
        }),
        pump: Some(Box::new(CefPump {
            host,
            commands: receiver,
            timers,
            state,
            theme_dir,
            generated,
            url_page,
            templates: None,
            origin: (view[0], view[1]),
            page_kind,
            listener: None,
            pause: PauseState::default(),
        })),
    })
}

impl CefEngine {
    /// Queues `command` for the surface thread and wakes it. A full queue drops the command (T-04-13).
    fn queue(&self, command: Command) {
        match self.commands.try_send(command) {
            Ok(()) => (self.wake)(),
            // The snapshot itself is kept in the state, so a dropped marker loses nothing: the next one runs it.
            Err(TrySendError::Full(Command::Data)) => {
                tracing::debug!("the CEF command queue is full, a data push waits")
            }
            Err(TrySendError::Full(command)) => {
                tracing::warn!(?command, "the CEF command queue is full, the command is dropped");
            }
            // The pump closed the browser already; there is nobody left to tell.
            Err(TrySendError::Disconnected(command)) => tracing::debug!(?command, "the CEF pump is gone"),
        }
    }

    /// Whether the last pause command paused.
    #[must_use]
    pub fn paused(&self) -> bool {
        self.state.page.paused()
    }

    /// The last volume the engine was given, 0..=100.
    #[must_use]
    pub fn volume(&self) -> u8 {
        self.state.page.volume()
    }

    /// Whether the wallpaper loops, as last set.
    #[must_use]
    pub fn looping(&self) -> bool {
        self.state.page.looping()
    }

    /// The value of the `ShuffleMode` call, as last set.
    #[must_use]
    pub fn shuffle(&self) -> bool {
        self.state.page.shuffle()
    }

    /// How the wallpaper is fitted, as last set.
    #[must_use]
    pub fn stretch(&self) -> Stretch {
        self.state.page.stretch()
    }
}

impl Engine for CefEngine {
    fn name(&self) -> &'static str {
        "Cef"
    }

    fn set_paused(&self, paused: bool, level: PauseLevel) -> Result<(), EngineError> {
        self.state.page.set_paused(paused);
        self.queue(Command::Pause { paused, level });
        Ok(())
    }

    fn set_volume(&self, volume: u8) -> Result<(), EngineError> {
        let volume = volume.min(100);
        self.state.page.set_volume(volume);
        self.queue(Command::Volume(volume));
        Ok(())
    }

    fn set_loop(&self, looping: bool) -> Result<(), EngineError> {
        self.state.page.set_looping(looping);
        self.queue(Command::Loop(looping));
        Ok(())
    }

    /// The browser's own audio mute (`SetAudioMuted`), so no mute outlives the renderer; it runs on the surface thread in the
    /// order of the other commands, after the browser exists (D-045).
    fn set_page_mute(&self, muted: bool) -> Result<(), EngineError> {
        self.queue(Command::PageMute(muted));
        Ok(())
    }

    /// A theme's page gets its `ShuffleMode` call with the next compatible push, which the command triggers; the YouTube
    /// page gets `setShuffle` at once.
    fn set_shuffle(&self, shuffle: bool) {
        self.state.page.set_shuffle(shuffle);
        self.queue(Command::Shuffle(shuffle));
    }

    fn set_stretch(&self, stretch: Stretch) -> Result<(), EngineError> {
        self.state.page.set_stretch(stretch);
        self.queue(Command::Stretch(stretch));
        Ok(())
    }

    /// A generated page plays at the engine volume only while this renderer plays the sound (D-02, D-06); a theme's own
    /// page reads the volume as `VolumeLevel` and is silenced by the page mute (PLAY-02, D-045).
    fn set_audio(&self, on: bool) -> Result<(), EngineError> {
        self.state.page.set_audio(on);
        self.queue(Command::Audio(on));
        Ok(())
    }

    /// The page follows the time base of its theme group (D-04, D-043): the epoch is kept for a page that has not loaded
    /// yet, and a generated page is told at once.
    fn set_time_base(&self, epoch_unix_ms: u64) {
        self.state.page.set_time_base(epoch_unix_ms);
        self.queue(Command::TimeBase(epoch_unix_ms));
    }

    /// A running CEF renderer cannot show another page in place: the service starts a new renderer for it.
    fn load_source(&self, _source: &Path, _settings: &PlaybackSettings) -> Result<(), EngineError> {
        Err(EngineError::Unsupported {
            what: "Showing another page in a running CEF renderer".to_owned(),
        })
    }

    /// A page has no timeline to follow; web clock following is Round C.
    fn clock(&self) -> Option<&dyn EngineClock> {
        None
    }

    /// The Heavy resume shows the browser window and Chromium's widget at once, and Chromium paints into them only with
    /// its first frame after the freeze, which dropped its surfaces: the window shows black until then (debug session
    /// cef-heavy-resume-stays-black, the blink at the resume).
    fn held_frame_above(&self) -> bool {
        true
    }

    /// Once Chromium has run two animation frames for the page after the resume, which the browser host asks for over
    /// the in-process DevTools protocol right after it shows the page; at once when it could not ask.
    fn shows_resumed_picture(&self) -> bool {
        self.repainted.shown()
    }

    /// DevTools open in a window of their own on the surface thread, only when asked (D-13).
    fn open_devtools(&self) -> Result<(), EngineError> {
        self.queue(Command::OpenDevTools);
        Ok(())
    }

    /// Keeps the changed control for the page and wakes the surface thread. A theme's own page and a generated page have a
    /// property listener; a URL page answers [`EngineError::Unsupported`].
    fn apply_property(&self, key: &str, control_json: &str) -> Result<(), EngineError> {
        if !self.has_listener {
            return Err(EngineError::Unsupported {
                what: "Property changes of a URL page".to_owned(),
            });
        }
        self.state.page.push_property(key, control_json);
        self.queue(Command::Property);
        Ok(())
    }

    fn takes_input(&self) -> bool {
        self.takes_input
    }

    /// Keeps the newest mouse move and queues one marker for a burst of consecutive moves; every other event is queued as
    /// it is, behind the move that came before it, so input keeps its order. A full queue drops the event without a word
    /// about its content (T-04-45).
    fn forward_input(&self, event: &InputEvent) {
        if let InputEvent::MouseMove { .. } = event {
            if self.state.moves.offer(*event) {
                match self.commands.try_send(Command::MouseMove) {
                    Ok(()) => (self.wake)(),
                    // Nobody will take it: the next move must queue a marker again.
                    Err(_) => self.state.moves.marker_dropped(),
                }
            }
            return;
        }
        // A move still waiting goes first: its marker would otherwise hand it to the page after this event.
        if let Some(moved) = self.state.moves.flush_before_other()
            && self.commands.try_send(Command::Input(moved)).is_err()
        {
            tracing::debug!("the CEF command queue is full or closed, an input event is dropped");
        }
        match self.commands.try_send(Command::Input(*event)) {
            Ok(()) => (self.wake)(),
            Err(_) => tracing::debug!("the CEF command queue is full or closed, an input event is dropped"),
        }
    }

    /// Keeps the newest snapshot of each group and queues one push for the surface thread. A text that is not JSON is
    /// dropped with a log line and the group keeps its last value.
    fn push_data(&self, data: Vec<(DataGroup, String)>) {
        self.state.page.store_data(data);
        self.queue(Command::Data);
    }
}

impl CefPump {
    /// Applies what the IPC threads queued. A pause or resume runs inside the page (PLAY-05, D-22); Heavy then hides the
    /// browser window and freezes the page lifecycle once the surface holds the picture (D-044), and no process is
    /// suspended and no debugger attached. While the page is paused no data or compatible call and no volume call reaches
    /// it; the newest values go out on the resume. Only the level of a page that applies the volume itself (no volume per
    /// process, [`CefStart::page_volume`]) is passed on at once, paused or not. The volume, loop, shuffle and stretch
    /// values were kept by the handle and the pages get them with the compatible calls. A changed loop or shuffle value
    /// runs those calls again at once (PLAY-01), the same push a data snapshot triggers.
    fn drain(&mut self) {
        // Several data markers in one wake run once: the state holds the newest snapshot of each group.
        let mut data_pushed = false;
        while let Ok(command) = self.commands.try_recv() {
            if command == Command::Data {
                data_pushed = true;
                continue;
            }
            // The controls are never logged: a passwordbox holds a secret.
            if command == Command::Property {
                self.apply_properties();
                continue;
            }
            // Input is never logged: it is what the user types and moves (T-04-45).
            match command {
                Command::MouseMove => {
                    if let Some(event) = self.state.moves.take_at_marker() {
                        self.post_input(&event);
                    }
                    continue;
                }
                Command::Input(event) => {
                    self.post_input(&event);
                    continue;
                }
                _ => {}
            }
            tracing::debug!(?command, "queued command reached the CEF thread");
            match command {
                Command::Data | Command::MouseMove | Command::Input(_) | Command::Property => {}
                Command::PageMute(muted) => self.host.set_audio_muted(muted),
                Command::OpenDevTools => self.host.open_devtools(),
                Command::Pause { paused, level } => {
                    self.apply_pause(paused, level == PauseLevel::Heavy);
                    if !paused {
                        let (data, volume) = self.pause.take_waiting();
                        data_pushed |= data;
                        if volume && self.generated.is_some() {
                            self.run(&page::volume_call(&self.state.page));
                        }
                    }
                }
                // A generated page is told the new value; a theme's own page gets the compatible calls again.
                Command::Loop(on) => match self.generated {
                    Some(page) => self.run(&js::PageCall {
                        kind: js::KIND_ENGINE,
                        key: "loop".to_owned(),
                        script: pages::loop_script(page, on),
                    }),
                    None => data_pushed = true,
                },
                // The YouTube page is told the new value; a theme's own page gets the compatible calls again.
                Command::Shuffle(on) => match self.generated {
                    Some(page) => {
                        if let Some(call) = page::shuffle_call(page, on) {
                            self.run(&call);
                        }
                    }
                    None => data_pushed = true,
                },
                Command::Stretch(stretch) => {
                    if let Some(page) = self.generated {
                        self.run(&js::PageCall {
                            kind: js::KIND_ENGINE,
                            key: "stretch".to_owned(),
                            script: pages::stretch_script(page, stretch),
                        });
                    }
                }
                Command::TimeBase(epoch) => {
                    if let Some(call) = js::time_base_call(self.generated, epoch) {
                        self.run(&call);
                    }
                }
                // A generated page is told the volume; a theme's own page gets the compatible calls again, so its
                // `VolumeLevel` follows the volume the user hears (PLAY-02).
                Command::Volume(_) | Command::Audio(_) => {
                    if page::volume_reruns_compatible(self.generated) {
                        if let Command::Volume(level) = command {
                            data_pushed = true;
                            // Where the page applies the volume itself (no volume per process) it gets the level at
                            // once, whatever the pause.
                            if self.host.set_page_volume(level) {
                                tracing::info!(level, "page volume applied");
                            }
                        }
                    } else if self.pause.volume_now() {
                        self.run(&page::volume_call(&self.state.page));
                    }
                }
            }
        }
        // A paused page gets nothing: the newest snapshot waits for the resume.
        if data_pushed && self.pause.data_now() {
            self.push_data();
        }
    }

    /// Carries out the steps of a pause or a resume in their order and logs the Heavy ones.
    fn apply_pause(&mut self, paused: bool, heavy: bool) {
        for step in self.pause.apply(paused, heavy) {
            match step {
                Step::PagePause => self.run(&js::pause_call(true)),
                Step::PageResume => self.run(&js::pause_call(false)),
                Step::Hold => {
                    let done = self.host.freeze();
                    tracing::info!(
                        engine = "Cef",
                        frozen = done.frozen(),
                        throttled = done == Freeze::Throttled,
                        "heavy pause"
                    );
                }
                Step::Release => {
                    if let Some(done) = self.host.thaw() {
                        tracing::info!(engine = "Cef", frozen = done.frozen(), "heavy resume");
                    }
                }
            }
        }
    }

    /// Tells the page every property change that waits, in the order the keys first changed: the page's listener
    /// format with the key and the control. A page without a usable listener gets nothing, as at the page load.
    fn apply_properties(&mut self) {
        let changes = self.state.page.take_properties();
        if changes.is_empty() || self.url_page {
            return;
        }
        let count = changes.len();
        let listener = self
            .listener
            .get_or_insert_with(|| page::property_listener(self.page_kind, &self.theme_dir, &self.state.page));
        let calls = page::property_change_calls(listener, changes);
        if calls.len() < count {
            tracing::debug!(count = count - calls.len(), "a property change makes no page call");
        }
        for call in calls {
            self.run(&call);
        }
    }

    /// Runs one call in the page, logged as a `page call` at debug.
    fn run(&self, call: &js::PageCall) {
        tracing::debug!(kind = call.kind, key = ?call.key, "page call");
        self.host.execute_script(&call.script);
    }

    /// Hands one input event to the page: the legacy message to the Chromium widget, positions relative to the
    /// surface.
    fn post_input(&mut self, event: &InputEvent) {
        match *event {
            // The wheel goes through the browser host, as in the legacy CefSharp engine.
            InputEvent::Wheel { delta, x, y } => {
                self.host
                    .send_mouse_wheel(x.saturating_sub(self.origin.0), y.saturating_sub(self.origin.1), delta);
            }
            InputEvent::FocusClick => {
                for (message, wparam, lparam) in focus_click_messages() {
                    self.host.post_to_widget(message, wparam, lparam);
                }
            }
            _ => {
                if let Some((message, wparam, lparam)) =
                    mouse_message(event, self.origin).or_else(|| key_message(event))
                {
                    self.host.post_to_widget(message, wparam, lparam);
                }
            }
        }
    }

    /// Runs the templates with the newest data in the page: the non-data keys again and each data key that has a snapshot.
    fn push_data(&mut self) {
        if self.generated.is_some() || self.url_page {
            return;
        }
        let templates = self
            .templates
            .get_or_insert_with(|| page::load_templates(&self.theme_dir));
        for call in page::push_calls(templates, &self.state.page) {
            self.host.execute_script(&call.script);
        }
    }

    /// Pumps CEF and arms the pump timer with the delay CEF asked for.
    fn pump(&self) {
        self.timers.set(CEF_PUMP_TIMER, self.host.do_work());
    }
}

impl SurfacePump for CefPump {
    fn on_wake(&mut self) {
        // A wake (CEF asked to be pumped, or a command arrived) pumps CEF.
        self.drain();
        self.pump();
    }

    fn on_timer(&mut self, id: u32) -> bool {
        if id != CEF_PUMP_TIMER {
            return false;
        }
        self.pump();
        true
    }

    fn set_rect(&mut self, rect: [i32; 4]) {
        self.origin = (rect[0], rect[1]);
        if let Err(error) = self.host.set_rect(rect) {
            tracing::warn!(%error, "cannot move the browser window");
        }
    }

    fn close(self: Box<Self>) {
        self.timers.kill(CEF_PUMP_TIMER);
        // The browser first: its window is a child of the surface.
        self.host.close();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU8;

    use super::*;

    #[test]
    fn a_missing_cef_is_a_missing_engine_and_other_failures_are_start_failures() {
        let missing = start_failure(&CefError::Load("x".to_owned()));
        let EngineError::Missing { hint, .. } = missing else {
            panic!("a missing library is not Missing: {missing:?}");
        };
        assert!(hint.contains("Reinstall Sucrose"));
        assert!(matches!(
            start_failure(&CefError::CreateBrowser),
            EngineError::Start { .. }
        ));
        assert!(matches!(
            start_failure(&CefError::Unsupported),
            EngineError::Start { .. }
        ));
    }

    /// An engine handle whose pump side is the returned receiver and whose wakes are counted, so the queue can be
    /// looked at without CEF or a message loop.
    fn handle(capacity: usize) -> (CefEngine, Receiver<Command>, Arc<AtomicU8>) {
        let (sender, receiver) = bounded(capacity);
        let wakes = Arc::new(AtomicU8::new(0));
        let counter = Arc::clone(&wakes);
        let engine = CefEngine {
            commands: sender,
            wake: Arc::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }),
            state: Arc::new(State::new(&PlaybackSettings::default(), &WebOptions::default(), None)),
            takes_input: true,
            has_listener: true,
            repainted: Arc::new(Repainted::default()),
        };
        (engine, receiver, wakes)
    }

    #[test]
    fn a_time_base_is_kept_and_queued_for_the_page() {
        let (engine, queue, wakes) = handle(4);

        engine.set_time_base(1_764_345_600_123);

        assert_eq!(engine.state.page.time_base(), Some(1_764_345_600_123));
        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [Command::TimeBase(1_764_345_600_123)]
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_burst_of_mouse_moves_queues_one_marker_and_keeps_the_newest_position() {
        let (engine, queue, wakes) = handle(4);

        for step in 0..100 {
            engine.forward_input(&InputEvent::MouseMove { x: step, y: 2 * step });
        }

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::MouseMove]);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert_eq!(
            engine.state.moves.pending(),
            Some(InputEvent::MouseMove { x: 99, y: 198 })
        );
    }

    #[test]
    fn a_click_keeps_its_place_between_the_moves_around_it() {
        let (engine, queue, _) = handle(8);
        let key = InputEvent::Key {
            vk: 0x41,
            scan: 0x1E,
            down: true,
            extended: false,
        };
        let first = InputEvent::MouseMove { x: 1, y: 1 };
        let second = InputEvent::MouseMove { x: 2, y: 2 };

        engine.forward_input(&first);
        engine.forward_input(&key);
        engine.forward_input(&second);

        // The move before the key is queued ahead of it and its marker is skipped; the move after it has its own.
        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [
                Command::MouseMove,
                Command::Input(first),
                Command::Input(key),
                Command::MouseMove
            ]
        );
        assert_eq!(
            engine.state.moves.take_at_marker(),
            None,
            "the first marker was left behind"
        );
        assert_eq!(engine.state.moves.take_at_marker(), Some(second));
    }

    #[test]
    fn a_generated_page_takes_no_input_and_the_handle_reports_what_it_was_started_with() {
        let (mut engine, _queue, _) = handle(1);
        assert!(engine.takes_input());

        engine.takes_input = false;

        assert!(!engine.takes_input());
    }

    #[test]
    fn a_move_that_found_the_queue_full_does_not_block_later_moves() {
        let (engine, queue, _) = handle(1);
        engine.queue(Command::Volume(1));

        engine.forward_input(&InputEvent::MouseMove { x: 1, y: 1 });
        assert_eq!(engine.state.moves.pending(), None, "nothing will take it");

        queue.try_iter().for_each(drop);
        engine.forward_input(&InputEvent::MouseMove { x: 2, y: 2 });
        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::MouseMove]);
    }

    #[test]
    fn commands_reach_the_queue_in_order_and_each_wakes_the_surface_thread() {
        let (engine, queue, wakes) = handle(8);

        engine.set_paused(true, PauseLevel::Heavy).expect("pause");
        engine.set_volume(40).expect("volume");
        engine.set_loop(false).expect("loop");
        engine.set_stretch(Stretch::Fill).expect("stretch");

        let queued: Vec<Command> = queue.try_iter().collect();
        assert_eq!(
            queued,
            [
                Command::Pause {
                    paused: true,
                    level: PauseLevel::Heavy
                },
                Command::Volume(40),
                Command::Loop(false),
                Command::Stretch(Stretch::Fill),
            ]
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 4);
    }

    #[test]
    fn a_shuffle_change_is_kept_by_the_engine_queued_for_the_surface_thread_and_part_of_the_compatible_state() {
        let (engine, queue, wakes) = handle(8);
        assert!(engine.shuffle(), "the legacy default is on");

        engine.set_shuffle(false);

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::Shuffle(false)]);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert!(!engine.shuffle());
        assert!(
            !engine.state.page.compatible().shuffle,
            "the ShuffleMode call carries the new value"
        );
    }

    #[test]
    fn the_engine_keeps_the_newest_value_of_each_setting() {
        let (engine, _queue, _wakes) = handle(8);

        engine.set_paused(true, PauseLevel::Light).expect("pause");
        engine.set_volume(250).expect("volume");
        engine.set_loop(false).expect("loop");
        engine.set_stretch(Stretch::Uniform).expect("stretch");

        assert!(engine.paused());
        assert_eq!(engine.volume(), 100, "the volume is capped at 100");
        assert!(!engine.looping());
        assert_eq!(engine.stretch(), Stretch::Uniform);
    }

    #[test]
    fn a_full_queue_drops_the_command_instead_of_blocking_the_caller() {
        let (engine, queue, wakes) = handle(1);

        engine.set_volume(10).expect("first");
        engine.set_volume(20).expect("second is dropped, not blocked");

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::Volume(10)]);
        assert_eq!(wakes.load(Ordering::SeqCst), 1, "a dropped command wakes nothing");
        assert_eq!(engine.volume(), 20, "the state still holds the newest value");
    }

    #[test]
    fn a_volume_command_gives_a_theme_page_its_volume_level_again() {
        let (engine, queue, _wakes) = handle(4);
        let templates = [(CompatibleKey::VolumeLevel, "Level({0});".to_owned())];

        engine.set_volume(50).expect("volume");

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::Volume(50)]);
        assert!(
            page::volume_reruns_compatible(None),
            "the pump runs the compatible calls for a theme page"
        );
        assert_eq!(page::push_calls(&templates, &engine.state.page)[0].script, "Level(50);");
        engine.set_volume(0).expect("silenced");
        assert_eq!(page::push_calls(&templates, &engine.state.page)[0].script, "Level(0);");
    }

    #[test]
    fn a_page_mute_is_queued_for_the_surface_thread_in_order_with_the_other_commands() {
        let (engine, queue, wakes) = handle(4);

        engine.set_page_mute(true).expect("mute");
        engine.set_volume(0).expect("volume");
        engine.set_page_mute(false).expect("unmute");

        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [Command::PageMute(true), Command::Volume(0), Command::PageMute(false)]
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn a_change_of_the_sound_role_is_kept_and_queued_so_a_generated_page_is_told_its_level() {
        let (engine, queue, wakes) = handle(4);
        assert!(
            engine.state.page.audio(),
            "a renderer plays the sound until it is told otherwise"
        );

        engine.set_audio(false).expect("audio");

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::Audio(false)]);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert!(!engine.state.page.audio());
        assert_eq!(page::volume_call(&engine.state.page).script, "SucroseVolume(0);");
    }

    #[test]
    fn a_theme_page_applies_the_volume_itself_only_where_the_sessions_cannot_carry_it() {
        assert_eq!(page_volume(false, false, 40), Some(40));
        assert_eq!(page_volume(false, false, 250), Some(100));
        assert_eq!(
            page_volume(false, true, 40),
            None,
            "a generated page has its own function"
        );
        assert_eq!(page_volume(true, false, 40), None, "Windows leaves it to the sessions");
        assert_eq!(page_volume(true, true, 40), None);
    }

    #[test]
    fn open_devtools_queues_a_command_for_the_surface_thread_and_wakes_it() {
        let (engine, queue, wakes) = handle(4);

        engine.open_devtools().expect("open devtools");

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::OpenDevTools]);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_property_change_waits_for_the_surface_thread_and_the_newest_control_of_a_key_wins() {
        let (engine, queue, wakes) = handle(8);

        engine.apply_property("amount", "{\"value\":1}").expect("apply");
        engine.apply_property("name", "{\"value\":\"a\"}").expect("apply");
        engine.apply_property("amount", "{\"value\":2.5}").expect("apply");

        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [Command::Property, Command::Property, Command::Property]
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 3);
        assert_eq!(
            engine.state.page.take_properties(),
            [
                ("amount".to_owned(), "{\"value\":2.5}".to_owned()),
                ("name".to_owned(), "{\"value\":\"a\"}".to_owned())
            ]
        );
        assert!(engine.state.page.take_properties().is_empty(), "taken once");
    }

    #[test]
    fn a_url_page_has_no_property_listener_and_a_generated_page_has() {
        let (mut engine, queue, _) = handle(4);
        engine.takes_input = false;
        engine
            .apply_property("amount", "{}")
            .expect("a generated page takes property changes");
        assert_eq!(queue.try_iter().count(), 1);
        engine.has_listener = false;

        let result = engine.apply_property("amount", "{}");

        assert!(matches!(result, Err(EngineError::Unsupported { .. })));
        assert_eq!(queue.try_iter().count(), 0);
    }

    #[test]
    fn each_renderer_slot_gets_its_own_debugging_port_and_zero_means_none() {
        assert_eq!(debugging_port(0, 5), None, "DeveloperPort 0 is no debugging at all");
        assert_eq!(debugging_port(9222, 0), Some(9222));
        assert_eq!(debugging_port(9222, 1), Some(9223));
        assert_eq!(
            debugging_port(65535, 1),
            None,
            "a sum above 65535 is refused, not wrapped"
        );
    }

    #[test]
    fn a_command_after_the_pump_is_gone_is_not_an_error() {
        let (engine, queue, _wakes) = handle(4);
        drop(queue);

        assert!(engine.set_volume(5).is_ok());
    }

    #[test]
    fn a_data_push_keeps_the_newest_snapshot_and_queues_one_marker_each() {
        let (engine, queue, wakes) = handle(8);

        engine.push_data(vec![(DataGroup::Date, r#"{"Day":1}"#.to_owned())]);
        engine.push_data(vec![(DataGroup::Date, r#"{"Day":2}"#.to_owned())]);

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::Data, Command::Data]);
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
        assert_eq!(
            engine.state.page.data(),
            [(DataGroup::Date, serde_json::json!({"Day": 2}))],
            "the newest snapshot of the group"
        );
    }

    #[test]
    fn a_full_queue_does_not_lose_the_newest_snapshot() {
        let (engine, queue, _wakes) = handle(1);

        engine.push_data(vec![(DataGroup::Date, r#"{"Day":1}"#.to_owned())]);
        engine.push_data(vec![(DataGroup::Date, r#"{"Day":2}"#.to_owned())]);

        assert_eq!(queue.try_iter().count(), 1, "the second marker was dropped");
        assert_eq!(
            engine.state.page.data(),
            [(DataGroup::Date, serde_json::json!({"Day": 2}))]
        );
    }

    #[test]
    fn a_heavy_pause_follows_the_light_one_and_the_resume_comes_last_in_the_queue() {
        let (engine, queue, wakes) = handle(8);

        engine.set_paused(true, PauseLevel::Light).expect("light");
        engine.set_paused(true, PauseLevel::Heavy).expect("heavy");
        engine.set_paused(false, PauseLevel::Heavy).expect("resume");

        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [
                Command::Pause {
                    paused: true,
                    level: PauseLevel::Light
                },
                Command::Pause {
                    paused: true,
                    level: PauseLevel::Heavy
                },
                Command::Pause {
                    paused: false,
                    level: PauseLevel::Heavy
                },
            ]
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 3);
        assert!(!engine.paused());
    }

    #[test]
    fn a_page_cannot_be_replaced_in_place_and_there_is_no_clock() {
        let (engine, _queue, _wakes) = handle(4);

        let result = engine.load_source(Path::new("C:/page/index.html"), &PlaybackSettings::default());

        assert!(matches!(result, Err(EngineError::Unsupported { .. })), "{result:?}");
        assert!(engine.clock().is_none());
        assert_eq!(engine.name(), "Cef");
    }
}
