//! WKWebView behind the [`Engine`] trait, in the shape of the WebView2 engine. A view is bound to the main thread, the
//! thread of the desktop surface, so the engine is split in two: [`WebKitEngine`] is the thread-safe handle the IPC and
//! clock threads call, and it only queues commands and wakes the surface thread; [`WebKitPump`] owns the host, drains the
//! queue and calls the page on the surface thread. No WebKit function is called from another thread.

//!
//! Every type the OS web view plays comes from the shared web core (D-21): Web, Gif, Video, Url and YouTube, with the
//! calls of the other engines. The property set and the argument names of the stored kind `WebView` are those of
//! WebView2, because the working copies are keyed by that name.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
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
    engine::{Engine, EngineClock, EngineError, Started, SurfaceHooks, SurfacePump},
};
use sucrose_engine_web::{
    args::WebEngine,
    js,
    moves::MoveSlot,
    origin::{self, Origin},
    page::{self, Complaints, PageKind, PageState},
    pages::{self, GeneratedPage, PageError},
    pause::{PauseState, Step},
    profile::{self, ProfileKind, ProfileLease},
    youtube,
};
use sucrose_ipc::protocol::{Assignment, PlaybackSettings};
use sucrose_platform::input::InputEvent;

use crate::{
    host::{self, Host, HostError, HostStart, Page},
    store::DataStore,
};

/// The engine name of WKWebView's web data folder (`<data_dir>/Web/WebKit`, D-35) and of its profile lock.
const PROFILE_ENGINE: &str = "WebKit";

/// How many commands may wait for the surface thread. A full queue drops the newest command and logs it, so the IPC
/// thread never blocks (T-04-13); the engine's state values below always hold the latest of each.
const QUEUE_CAPACITY: usize = 64;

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
    Loop(bool),
    /// The value of the `ShuffleMode` call changed (PLAY-01).
    Shuffle(bool),
    Stretch(Stretch),
    /// The shared time base of the theme group arrived or moved (D-043): a generated page is told the epoch.
    TimeBase(u64),
    /// The page is muted or unmuted (PLAY-02, D-045): the renderer's mute, carried out inside the page.
    PageMute(bool),
    /// A data snapshot arrived: run the templates with the newest values (kept in the [`PageState`]).
    Data,
    /// A property changed in the editor: the changes wait in [`PageState::take_properties`], one marker per change. The
    /// marker carries nothing because a control can hold a password and a command is logged.
    Property,
    /// A mouse move is waiting in the shared pending slot; one marker covers a whole burst of moves.
    MouseMove,
    /// One input event the renderer's filters let through.
    Input(InputEvent),
}

/// The newest mouse move not yet handed to the page: a mouse moves a thousand times a second, so moves are coalesced in
/// this slot instead of filling the command queue.
type PendingMove = Arc<MoveSlot<InputEvent>>;

/// The state a renderer starts with: not paused, the playback settings and the web options of its assignment.
fn initial_state(
    settings: &PlaybackSettings,
    theme_type: &str,
    shuffle: bool,
    working_copy: Option<PathBuf>,
) -> PageState {
    PageState::new(
        false,
        settings.volume,
        settings.looping,
        shuffle,
        settings.stretch,
        theme_type,
    )
    .with_working_copy(working_copy)
}

/// Why the page can no longer be shown, once the host knows.
type Failure = Arc<Mutex<Option<String>>>;

/// The volume and the mute of a page. WKWebView has no mute of its own for one view, so both are a level inside the page
/// (D-045, 06-CONTEXT D-22): a sound the page volume script does not reach is neither turned down nor muted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageVolume {
    volume: u8,
    muted: bool,
}

impl PageVolume {
    /// A page that plays at `volume` (0..=100) and is not muted.
    #[must_use]
    pub fn new(volume: u8) -> Self {
        Self {
            volume: volume.min(100),
            muted: false,
        }
    }

    /// Keeps the new volume.
    pub fn set_volume(&mut self, volume: u8) {
        self.volume = volume.min(100);
    }

    /// Mutes or unmutes the page.
    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    /// The level the page gets: 0 while it is muted, else the volume.
    #[must_use]
    pub fn level(&self) -> u8 {
        if self.muted { 0 } else { self.volume }
    }
}

/// The volume call that silences a generated page.
fn silence_call() -> js::PageCall {
    js::PageCall {
        kind: js::KIND_ENGINE,
        key: "volume".to_owned(),
        script: pages::volume_script(0),
    }
}

/// The thread-safe handle of a WKWebView renderer.
pub struct WebKitEngine {
    failure: Failure,
    commands: Sender<Command>,
    /// Wakes the surface thread's message loop; callable from any thread.
    wake: Arc<dyn Fn() + Send + Sync>,
    state: Arc<PageState>,
    pending_move: PendingMove,
    /// Whether the page takes forwarded input: a Web or Url page does, a generated Gif, Video or YouTube page does not.
    takes_input: bool,
    /// Whether the page has a property listener: every page but a Url page does (PROP-02).
    has_listener: bool,
    /// Whether the page is muted, for a generated page that loads meanwhile.
    muted: Arc<AtomicBool>,
    /// Whether the page painted again since it was last held; a page that was never held did.
    shown: Arc<AtomicBool>,
}

impl std::fmt::Debug for WebKitEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebKitEngine")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// The surface-thread half of a WKWebView renderer: owns the host and is the only thing that calls WebKit.
pub struct WebKitPump {
    host: Host,
    /// The web data folder this renderer holds. Below the host, so it is let go of after the web view is gone; the lock
    /// of the persistent folder goes with it, or with the process.
    _lease: Option<ProfileLease>,
    commands: Receiver<Command>,
    state: Arc<PageState>,
    pending_move: PendingMove,
    theme_dir: PathBuf,
    /// The generated page this renderer shows (a Gif, Video or YouTube theme), `None` for a theme's own page.
    generated: Option<GeneratedPage>,
    /// Whether this renderer shows the address of a Url theme: such a page gets no compatible calls and no data.
    url_page: bool,
    /// The non-empty templates of the theme, read when the first snapshot arrives.
    templates: Option<Vec<(CompatibleKey, String)>>,
    /// What the page shows, for the listener of its property changes.
    page_kind: PageKind,
    /// The `PropertyListener` format of the working copy, the theme's own file or the built-in set, read when the first
    /// change arrives.
    listener: Option<String>,
    /// Whether the page is paused or held, and what waited for the resume (PERF-01, PLAY-05).
    pause: PauseState,
    /// The volume and the mute the page plays with.
    volume: PageVolume,
    /// [`WebKitEngine`]'s `shown`.
    shown: Arc<AtomicBool>,
}

/// Why WKWebView did not start, as the engine failure the renderer reports.
fn start_failure(error: &HostError) -> EngineError {
    match error {
        HostError::Unsupported => EngineError::Unsupported {
            what: "WKWebView on this system".to_owned(),
        },
        other => EngineError::Start {
            reason: other.to_string(),
        },
    }
}

/// What the web view loads for a wallpaper of `kind`. A Url theme goes straight to its address, which the theme gate
/// verified (http or https only). A Gif or Video theme plays through a generated page on the scheme, a YouTube theme
/// through Sucrose's own YouTube page under its https address (06-CONTEXT D-57 (4)), and every other theme is its own
/// page on the scheme.
fn wallpaper_page(kind: WallpaperType, theme_dir: &Path, source: &str) -> Result<Page, PageError> {
    Ok(match kind {
        WallpaperType::Url => Page::Address(source.to_owned()),
        WallpaperType::YouTube => Page::YouTube(pages::youtube_document(source)?),
        _ => Page::Address(
            pages::prepare_on(Origin::WebKit, kind, theme_dir, source)?
                .unwrap_or_else(|| origin::page_url_on(Origin::WebKit, theme_dir, source)),
        ),
    })
}

/// What hides YouTube's own title, controls and panels inside the player's frame. Only Sucrose's YouTube page holds such a
/// frame of its own; a website that shows a YouTube video keeps the player as YouTube draws it.
fn player_frame_script(page: &Page) -> Option<String> {
    matches!(page, Page::YouTube(_)).then(youtube::player_frame_script)
}

/// The web data folder of this renderer (D-33, D-040): `<data_dir>/Web/WebKit` when the service chose this renderer (the
/// primary monitor's) to ask for it and no other running WKWebView renderer holds it, otherwise an emptied ephemeral
/// folder of this slot. A failure to get any folder is logged and the page keeps nothing.
fn acquire_profile(slot: u8, wanted: ProfileKind) -> Option<ProfileLease> {
    let web = sucrose_core::paths::web_dir()?;
    let ephemeral = sucrose_core::paths::cache_dir()?.join("WebEphemeral");
    match profile::acquire(&web, PROFILE_ENGINE, &ephemeral, slot, wanted, profile::START_WAIT) {
        Ok(lease) => Some(lease),
        Err(error) => {
            tracing::warn!(%error, engine = PROFILE_ENGINE, slot, "no web profile folder; the page keeps nothing");
            None
        }
    }
}

/// The data folder and the data store of this renderer. The folder's line is logged once the store is known, so its
/// kind is the one the page really gets.
fn web_data(slot: u8, monitor: &str, wanted: ProfileKind) -> (Option<ProfileLease>, DataStore) {
    let lease = acquire_profile(slot, wanted);
    let store = DataStore::for_lease(lease.as_ref(), host::new_identifier);
    if let Some(lease) = &lease {
        let kind = store.kind();
        tracing::info!(
            kind = ?kind,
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
    }
    (lease, store)
}

/// Starts WKWebView on the calling thread, which must be the main thread, the one that owns the surface `wid` and runs
/// its message loop, showing the page of the assignment. Returns the thread-safe handle and the pump the loop drives.
///
/// # Errors
/// [`EngineError::Unsupported`] on a system without WKWebView and [`EngineError::Start`] for every other failure.
pub fn start(wid: u64, assignment: &Assignment, hooks: SurfaceHooks) -> Result<Started, EngineError> {
    // Nothing is written for a system without WKWebView.
    if !crate::BUILT {
        return Err(start_failure(&HostError::Unsupported));
    }
    let SurfaceHooks {
        proxy,
        timers: _,
        on_playing,
        on_data_wanted,
    } = hooks;
    let failure = Failure::default();
    let failed = Arc::clone(&failure);
    let quit = proxy.clone();
    let told = AtomicBool::new(false);
    let asked = AtomicBool::new(false);
    let complaints = Complaints::default();
    let theme_dir = PathBuf::from(&assignment.theme_dir);
    let calls_dir = theme_dir.clone();
    let wanted_dir = theme_dir.clone();
    let web = &assignment.web;
    let state = Arc::new(initial_state(
        &assignment.settings,
        &web.theme_type,
        web.shuffle,
        assignment.properties.as_ref().map(PathBuf::from),
    ));
    let calls_state = Arc::clone(&state);
    let muted = Arc::new(AtomicBool::new(false));
    let calls_muted = Arc::clone(&muted);
    let shown = Arc::new(AtomicBool::new(true));
    let generated = GeneratedPage::for_kind(assignment.kind);
    let is_generated = generated.is_some();
    let page_kind = PageKind::for_wallpaper(assignment.kind, WebEngine::WebView2);
    let url_page = assignment.kind == WallpaperType::Url;

    let page = wallpaper_page(assignment.kind, &theme_dir, &assignment.source).map_err(|error| {
        tracing::error!(%error, kind = ?assignment.kind, "cannot prepare the generated page");
        EngineError::Start {
            reason: error.to_string(),
        }
    })?;
    let player_frame_script = player_frame_script(&page);
    let (lease, data_store) = web_data(assignment.slot, &assignment.monitor, assignment.web_profile);
    tracing::info!(
        developer_mode = web.developer_mode,
        allow_invalid_certificates = web.allow_invalid_certificates,
        user_agent = ?web.user_agent,
        "web view settings"
    );
    let host_start = HostStart {
        // The theme folder first, then the generated content (D-14).
        roots: [
            Some(theme_dir.clone()),
            sucrose_core::paths::cache_dir().map(|dir| dir.join("Content")),
        ]
        .into_iter()
        .flatten()
        .collect(),
        page,
        page_calls: Arc::new(move |_url, status| {
            let mut calls = page::page_calls(page_kind, &calls_dir, status, &calls_state, &complaints);
            // The calls of a generated page carry the engine's volume; a muted one is silenced after them.
            if is_generated && status == 200 && calls_muted.load(Ordering::SeqCst) {
                calls.push(silence_call());
            }
            calls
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
        document_start_script: page::document_start_script(page_kind, assignment.time_base),
        // A theme's own page (Web, Url) takes the volume from Sucrose's page script; a generated page applies it itself.
        page_volume_shim: generated
            .is_none()
            .then(|| pages::page_volume_shim(assignment.settings.volume)),
        player_frame_script,
        data_store,
        user_agent: web.user_agent.clone(),
        developer_mode: web.developer_mode,
        allow_invalid_certificates: web.allow_invalid_certificates,
        // The renderer ends as a failed start, so the restart budget applies and the service shows the reason (D-22).
        on_failed: Arc::new(move |reason| {
            *failed.lock().unwrap_or_else(PoisonError::into_inner) = Some(reason.to_owned());
            quit.quit();
        }),
    };
    let host = Host::start(wid, &host_start).map_err(|error| {
        tracing::error!(%error, "cannot start WKWebView");
        start_failure(&error)
    })?;

    let (sender, receiver) = bounded(QUEUE_CAPACITY);
    let pending_move = PendingMove::default();
    Ok(Started {
        engine: Arc::new(WebKitEngine {
            failure,
            commands: sender,
            wake: Arc::new(move || proxy.wake()),
            state: Arc::clone(&state),
            pending_move: Arc::clone(&pending_move),
            takes_input: page_kind.takes_input(),
            has_listener: !url_page,
            muted,
            shown: Arc::clone(&shown),
        }),
        pump: Some(Box::new(WebKitPump {
            host,
            _lease: lease,
            commands: receiver,
            state,
            pending_move,
            theme_dir,
            generated,
            url_page,
            templates: None,
            page_kind,
            listener: None,
            pause: PauseState::default(),
            volume: PageVolume::new(assignment.settings.volume),
            shown,
        })),
    })
}

impl WebKitEngine {
    /// Queues `command` for the surface thread and wakes it. A full queue drops the command (T-04-13).
    fn queue(&self, command: Command) {
        match self.commands.try_send(command) {
            Ok(()) => (self.wake)(),
            // The snapshot itself is kept in the state, so a dropped marker loses nothing: the next one runs it.
            Err(TrySendError::Full(Command::Data)) => {
                tracing::debug!("the WKWebView command queue is full, a data push waits");
            }
            Err(TrySendError::Full(command)) => {
                tracing::warn!(?command, "the WKWebView command queue is full, the command is dropped");
            }
            // The pump closed the web view already; there is nobody left to tell.
            Err(TrySendError::Disconnected(command)) => tracing::debug!(?command, "the WKWebView pump is gone"),
        }
    }

    /// Whether the last pause command paused.
    #[must_use]
    pub fn paused(&self) -> bool {
        self.state.paused()
    }

    /// The last volume the engine was given, 0..=100.
    #[must_use]
    pub fn volume(&self) -> u8 {
        self.state.volume()
    }

    /// Whether the wallpaper loops, as last set.
    #[must_use]
    pub fn looping(&self) -> bool {
        self.state.looping()
    }

    /// The value of the `ShuffleMode` call, as last set.
    #[must_use]
    pub fn shuffle(&self) -> bool {
        self.state.shuffle()
    }

    /// How the wallpaper is fitted, as last set.
    #[must_use]
    pub fn stretch(&self) -> Stretch {
        self.state.stretch()
    }
}

// `open_devtools` keeps the trait's refusal: WKWebView has no call that opens an inspector, only Safari's Develop menu
// does, for a view the developer setting made inspectable (06-CONTEXT D-22).
impl Engine for WebKitEngine {
    fn name(&self) -> &'static str {
        "WebKit"
    }

    fn runtime_failure(&self) -> Option<String> {
        self.failure.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set_paused(&self, paused: bool, level: PauseLevel) -> Result<(), EngineError> {
        self.state.set_paused(paused);
        self.queue(Command::Pause { paused, level });
        Ok(())
    }

    fn set_volume(&self, volume: u8) -> Result<(), EngineError> {
        let volume = volume.min(100);
        self.state.set_volume(volume);
        self.queue(Command::Volume(volume));
        Ok(())
    }

    fn set_loop(&self, looping: bool) -> Result<(), EngineError> {
        self.state.set_looping(looping);
        self.queue(Command::Loop(looping));
        Ok(())
    }

    /// A theme's page gets its `ShuffleMode` call with the next compatible push, which the command triggers; the YouTube
    /// page gets `setShuffle` at once.
    fn set_shuffle(&self, shuffle: bool) {
        self.state.set_shuffle(shuffle);
        self.queue(Command::Shuffle(shuffle));
    }

    fn set_stretch(&self, stretch: Stretch) -> Result<(), EngineError> {
        self.state.set_stretch(stretch);
        self.queue(Command::Stretch(stretch));
        Ok(())
    }

    /// A generated page plays at the engine volume only while this renderer plays the sound (D-02, D-06).
    fn set_audio(&self, on: bool) -> Result<(), EngineError> {
        self.state.set_audio(on);
        self.queue(Command::Audio(on));
        Ok(())
    }

    /// A running WKWebView renderer does not show another page in place: the service starts a new renderer, as for CEF.
    fn load_source(&self, _source: &Path, _settings: &PlaybackSettings) -> Result<(), EngineError> {
        Err(EngineError::Unsupported {
            what: "Showing another page in a running WKWebView renderer".to_owned(),
        })
    }

    /// The page follows the time base of its theme group (D-04, D-043): the epoch is kept for a page that has not loaded
    /// yet, and a generated page is told at once.
    fn set_time_base(&self, epoch_unix_ms: u64) {
        self.state.set_time_base(epoch_unix_ms);
        self.queue(Command::TimeBase(epoch_unix_ms));
    }

    /// WKWebView has no mute of one view in its public interface, so the page is muted inside (06-CONTEXT D-22). It
    /// ends with the page, so no mute outlives the renderer.
    fn set_page_mute(&self, muted: bool) -> Result<(), EngineError> {
        self.muted.store(muted, Ordering::SeqCst);
        self.queue(Command::PageMute(muted));
        Ok(())
    }

    /// A page has no timeline to follow.
    fn clock(&self) -> Option<&dyn EngineClock> {
        None
    }

    /// A held view shows nothing of its own until the page has painted again after the release, so the held frame stays
    /// above it until then.
    fn held_frame_above(&self) -> bool {
        true
    }

    /// Once the page has run two animation frames after the resume.
    fn shows_resumed_picture(&self) -> bool {
        self.shown.load(Ordering::SeqCst)
    }

    /// Keeps the changed control for the page and wakes the surface thread. A theme's own page and a generated page have a
    /// property listener; a URL page answers [`EngineError::Unsupported`].
    fn apply_property(&self, key: &str, control_json: &str) -> Result<(), EngineError> {
        if !self.has_listener {
            return Err(EngineError::Unsupported {
                what: "Property changes of a URL page".to_owned(),
            });
        }
        self.state.push_property(key, control_json);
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
            if self.pending_move.offer(*event) {
                match self.commands.try_send(Command::MouseMove) {
                    Ok(()) => (self.wake)(),
                    // Nobody will take it: the next move must queue a marker again.
                    Err(_) => self.pending_move.marker_dropped(),
                }
            }
            return;
        }
        // A move still waiting goes first: its marker would otherwise hand it to the page after this event.
        if let Some(moved) = self.pending_move.flush_before_other()
            && self.commands.try_send(Command::Input(moved)).is_err()
        {
            tracing::debug!("the WKWebView command queue is full or closed, an input event is dropped");
        }
        match self.commands.try_send(Command::Input(*event)) {
            Ok(()) => (self.wake)(),
            Err(_) => tracing::debug!("the WKWebView command queue is full or closed, an input event is dropped"),
        }
    }

    /// Keeps the newest snapshot of each group and queues one push for the surface thread. A text that is not JSON is
    /// dropped with a log line and the group keeps its last value.
    fn push_data(&self, data: Vec<(DataGroup, String)>) {
        self.state.store_data(data);
        self.queue(Command::Data);
    }
}

impl WebKitPump {
    /// Applies what the IPC threads queued. While the page is paused no data or compatible call and no volume call of a
    /// generated page reaches it; the newest values go out on the resume. The volume, loop, shuffle and stretch values were kept by the
    /// handle and the pages get them with the compatible calls. A changed loop or shuffle value runs those calls again at
    /// once (PLAY-01), the same push a data snapshot triggers.
    fn drain(&mut self) {
        // Several data markers in one wake run once: the state holds the newest snapshot of each group.
        let mut data_pushed = false;
        while let Ok(command) = self.commands.try_recv() {
            // Input is never logged: it is what the user types and moves (T-04-45).
            match command {
                Command::Data => {
                    data_pushed = true;
                    continue;
                }
                Command::MouseMove => {
                    if let Some(event) = self.pending_move.take_at_marker() {
                        self.host.send_input(&event);
                    }
                    continue;
                }
                Command::Input(event) => {
                    self.host.send_input(&event);
                    continue;
                }
                _ => {}
            }
            tracing::debug!(?command, "queued command reached the WKWebView thread");
            match command {
                Command::Data | Command::MouseMove | Command::Input(_) => {}
                Command::PageMute(muted) => {
                    self.volume.set_muted(muted);
                    self.apply_volume();
                }
                Command::Property => self.apply_properties(),
                Command::Pause { paused, level } => {
                    self.apply_pause(paused, level == PauseLevel::Heavy);
                    if !paused {
                        let (data, volume) = self.pause.take_waiting();
                        data_pushed |= data;
                        if volume && self.generated.is_some() {
                            self.run(&self.volume_call());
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
                Command::Volume(level) => {
                    self.volume.set_volume(level);
                    data_pushed |= page::volume_reruns_compatible(self.generated);
                    self.apply_volume();
                }
                // Whether this renderer plays the sound is told to a generated page only; a theme's own page is muted.
                Command::Audio(_) => {
                    if self.generated.is_some() {
                        self.apply_volume();
                    }
                }
            }
        }
        // A paused page gets nothing: the newest snapshot waits for the resume.
        if data_pushed && self.pause.data_now() {
            self.push_data();
        }
    }

    /// Gives the page the level of its volume and mute. A theme's own page or a website gets it inside the page and its
    /// frames, whatever the pause, and keeps it for the documents that follow; a generated page gets its volume call,
    /// which waits for the resume.
    fn apply_volume(&mut self) {
        if self.generated.is_none() {
            let level = self.volume.level();
            self.host.set_page_volume(level);
            tracing::info!(level, "page volume applied");
        } else if self.pause.volume_now() {
            self.run(&self.volume_call());
        }
    }

    /// The volume call of a generated page: 0 while it is muted, else what [`page::volume_call`] says.
    fn volume_call(&self) -> js::PageCall {
        if self.volume.muted {
            silence_call()
        } else {
            page::volume_call(&self.state)
        }
    }

    /// Carries out the steps of a pause or a resume in their order and logs the Heavy ones.
    fn apply_pause(&mut self, paused: bool, heavy: bool) {
        for step in self.pause.apply(paused, heavy) {
            match step {
                Step::PagePause => self.run(&js::pause_call(true)),
                Step::PageResume => self.run(&js::pause_call(false)),
                Step::Hold => {
                    self.shown.store(false, Ordering::SeqCst);
                    self.host.hold();
                    tracing::info!(engine = "WebKit", "heavy pause");
                }
                Step::Release => {
                    self.host.release(&self.shown);
                    tracing::info!(engine = "WebKit", "heavy resume");
                }
            }
        }
    }

    /// Tells the page every property change that waits, in the order the keys first changed: the page's listener format
    /// with the key and the control. A page without a usable listener gets nothing, as at the page load.
    fn apply_properties(&mut self) {
        let changes = self.state.take_properties();
        if changes.is_empty() || self.url_page {
            return;
        }
        let count = changes.len();
        let listener = self
            .listener
            .get_or_insert_with(|| page::property_listener(self.page_kind, &self.theme_dir, &self.state));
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

    /// Runs the templates with the newest data in the page: the non-data keys again and each data key that has a
    /// snapshot.
    fn push_data(&mut self) {
        if self.generated.is_some() || self.url_page {
            return;
        }
        let templates = self
            .templates
            .get_or_insert_with(|| page::load_templates(&self.theme_dir));
        for call in page::push_calls(templates, &self.state) {
            self.host.execute_script(&call.script);
        }
    }
}

impl SurfacePump for WebKitPump {
    fn on_wake(&mut self) {
        self.drain();
    }

    fn on_timer(&mut self, _id: u32) -> bool {
        false
    }

    /// The view follows the surface's view by its autoresizing mask, so the rectangle plays no part.
    fn set_rect(&mut self, _rect: [i32; 4]) {
        self.host.fit();
    }

    fn close(self: Box<Self>) {
        self.host.close();
    }
}

#[cfg(test)]
mod tests {
    use std::{
        path::Path,
        sync::atomic::{AtomicU8, Ordering},
    };

    use sucrose_core::compatible::CompatibleKey;
    use sucrose_platform::input::MouseButton;

    use super::*;

    /// An engine handle whose pump side is the returned receiver and whose wakes are counted, so the queue can be looked
    /// at without a web view or a message loop.
    fn handle(capacity: usize) -> (WebKitEngine, Receiver<Command>, Arc<AtomicU8>) {
        let (sender, receiver) = bounded(capacity);
        let wakes = Arc::new(AtomicU8::new(0));
        let counter = Arc::clone(&wakes);
        let engine = WebKitEngine {
            failure: Failure::default(),
            commands: sender,
            wake: Arc::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }),
            state: Arc::new(initial_state(&PlaybackSettings::default(), "Dark", true, None)),
            pending_move: PendingMove::default(),
            takes_input: true,
            has_listener: true,
            muted: Arc::default(),
            shown: Arc::new(AtomicBool::new(true)),
        };
        (engine, receiver, wakes)
    }

    #[test]
    fn only_the_page_of_a_youtube_theme_gets_the_script_for_the_players_frame() {
        let theme = Path::new("/themes/one");
        let video = "https://www.youtube.com/watch?v=abc";

        let youtube = wallpaper_page(WallpaperType::YouTube, theme, video).expect("a page");
        assert_eq!(player_frame_script(&youtube), Some(youtube::player_frame_script()));

        // A website is the person's own choice, also when it is YouTube itself.
        for (kind, source) in [(WallpaperType::Url, video), (WallpaperType::Web, "index.html")] {
            let page = wallpaper_page(kind, theme, source).expect("a page");
            assert_eq!(player_frame_script(&page), None, "{kind:?}");
        }
    }

    #[test]
    fn a_host_that_cannot_start_is_a_start_failure_and_another_system_says_so() {
        assert!(matches!(
            start_failure(&HostError::Unsupported),
            EngineError::Unsupported { .. }
        ));
        for error in [HostError::NotMainThread, HostError::NoView, HostError::Address] {
            assert!(matches!(start_failure(&error), EngineError::Start { .. }), "{error}");
        }
    }

    #[test]
    fn commands_reach_the_queue_in_order_and_each_wakes_the_surface_thread() {
        let (engine, queue, wakes) = handle(8);

        engine.set_paused(true, PauseLevel::Heavy).expect("pause");
        engine.set_volume(40).expect("volume");
        engine.set_loop(false).expect("loop");
        engine.set_shuffle(false);
        engine.set_stretch(Stretch::Fill).expect("stretch");

        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [
                Command::Pause {
                    paused: true,
                    level: PauseLevel::Heavy
                },
                Command::Volume(40),
                Command::Loop(false),
                Command::Shuffle(false),
                Command::Stretch(Stretch::Fill),
            ]
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 5);
        assert!(engine.paused() && !engine.looping() && !engine.shuffle());
        assert_eq!((engine.volume(), engine.stretch()), (40, Stretch::Fill));
    }

    #[test]
    fn a_time_base_is_kept_and_queued_for_the_page() {
        let (engine, queue, wakes) = handle(4);

        engine.set_time_base(1_764_345_600_123);

        assert_eq!(engine.state.time_base(), Some(1_764_345_600_123));
        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [Command::TimeBase(1_764_345_600_123)]
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_full_queue_drops_the_command_without_blocking_and_the_state_keeps_the_newest_value() {
        let (engine, queue, wakes) = handle(1);

        engine.set_volume(10).expect("volume");
        engine.set_volume(70).expect("volume");

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::Volume(10)]);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert_eq!(engine.volume(), 70);
    }

    #[test]
    fn a_web_page_takes_input() {
        let (engine, _queue, _) = handle(1);

        assert!(engine.takes_input());
    }

    #[test]
    fn a_generated_page_takes_no_input_and_the_handle_reports_what_it_was_started_with() {
        let (mut engine, _queue, _) = handle(1);
        assert!(engine.takes_input());

        engine.takes_input = false;

        assert!(!engine.takes_input());
    }

    #[test]
    fn a_burst_of_moves_queues_one_marker_and_keeps_the_newest_move() {
        let (engine, queue, wakes) = handle(8);

        for x in 1..=5 {
            engine.forward_input(&InputEvent::MouseMove { x, y: 2 });
        }

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::MouseMove]);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert_eq!(
            engine.pending_move.pending(),
            Some(InputEvent::MouseMove { x: 5, y: 2 })
        );
    }

    #[test]
    fn a_click_keeps_its_place_between_the_moves_around_it() {
        let (engine, queue, _) = handle(8);
        let click = InputEvent::Button {
            button: MouseButton::Left,
            down: true,
            x: 1,
            y: 1,
        };
        let first = InputEvent::MouseMove { x: 1, y: 1 };
        let second = InputEvent::MouseMove { x: 2, y: 2 };

        engine.forward_input(&first);
        engine.forward_input(&click);
        engine.forward_input(&second);

        // The move before the click is queued ahead of it and its marker is skipped; the move after it has its own.
        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [
                Command::MouseMove,
                Command::Input(first),
                Command::Input(click),
                Command::MouseMove
            ]
        );
        assert_eq!(
            engine.pending_move.take_at_marker(),
            None,
            "the first marker was left behind"
        );
        assert_eq!(engine.pending_move.take_at_marker(), Some(second));
    }

    #[test]
    fn a_dropped_move_marker_lets_the_next_move_queue_a_new_one() {
        let (engine, queue, _) = handle(1);
        engine.set_volume(1).expect("fills the queue");

        engine.forward_input(&InputEvent::MouseMove { x: 1, y: 1 });

        assert_eq!(engine.pending_move.pending(), None);
        assert_eq!(queue.try_iter().count(), 1, "only the volume command is queued");
    }

    #[test]
    fn other_events_are_queued_as_they_are_and_a_full_queue_drops_them() {
        let (engine, queue, wakes) = handle(1);
        let key = InputEvent::Key {
            vk: 0x41,
            scan: 0x1E,
            down: true,
            extended: false,
        };

        engine.forward_input(&key);
        engine.forward_input(&InputEvent::FocusClick);

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::Input(key)]);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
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
        assert_eq!(page::push_calls(&templates, &engine.state)[0].script, "Level(50);");
        engine.set_volume(0).expect("silenced");
        assert_eq!(page::push_calls(&templates, &engine.state)[0].script, "Level(0);");
    }

    #[test]
    fn a_change_of_the_sound_role_is_kept_and_queued_so_a_generated_page_is_told_its_level() {
        let (engine, queue, wakes) = handle(4);
        assert!(
            engine.state.audio(),
            "a renderer plays the sound until it is told otherwise"
        );

        engine.set_audio(false).expect("audio");

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::Audio(false)]);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert!(!engine.state.audio());
        assert_eq!(page::volume_call(&engine.state).script, "SucroseVolume(0);");
    }

    #[test]
    fn the_volume_is_capped_at_100() {
        let (engine, _queue, _) = handle(2);

        engine.set_volume(250).expect("volume");

        assert_eq!(engine.volume(), 100);
    }

    /// The stored snapshots as compact JSON text.
    fn snapshots(engine: &WebKitEngine) -> Vec<(DataGroup, String)> {
        engine
            .state
            .data()
            .into_iter()
            .map(|(group, value)| (group, value.to_string()))
            .collect()
    }

    #[test]
    fn a_data_push_keeps_the_newest_snapshot_and_queues_one_marker_each() {
        let (engine, queue, wakes) = handle(8);

        engine.push_data(vec![(DataGroup::Date, r#"{"Day":1}"#.to_owned())]);
        engine.push_data(vec![(DataGroup::Date, r#"{"Day":2}"#.to_owned())]);

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::Data, Command::Data]);
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
        assert_eq!(snapshots(&engine), [(DataGroup::Date, r#"{"Day":2}"#.to_owned())]);
    }

    #[test]
    fn a_full_queue_does_not_lose_the_newest_snapshot() {
        let (engine, queue, _) = handle(1);

        engine.push_data(vec![(DataGroup::Date, r#"{"Day":1}"#.to_owned())]);
        engine.push_data(vec![(DataGroup::Date, r#"{"Day":2}"#.to_owned())]);

        assert_eq!(queue.try_iter().count(), 1, "the second marker was dropped");
        assert_eq!(snapshots(&engine), [(DataGroup::Date, r#"{"Day":2}"#.to_owned())]);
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
            engine.state.take_properties(),
            [
                ("amount".to_owned(), "{\"value\":2.5}".to_owned()),
                ("name".to_owned(), "{\"value\":\"a\"}".to_owned())
            ]
        );
        assert!(engine.state.take_properties().is_empty(), "taken once");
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
    fn open_devtools_is_refused_because_only_safari_opens_the_inspector() {
        let (engine, queue, wakes) = handle(2);

        let result = engine.open_devtools();

        assert!(matches!(result, Err(EngineError::Unsupported { .. })));
        assert_eq!(queue.try_iter().count(), 0, "nothing is queued");
        assert_eq!(wakes.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_mute_is_a_page_factor_of_zero_and_the_volume_comes_back() {
        let mut page = PageVolume::new(80);
        assert_eq!(page.level(), 80);

        page.set_muted(true);
        assert_eq!(page.level(), 0);
        page.set_volume(30);
        assert_eq!(page.level(), 0, "the volume set while muted waits");
        page.set_muted(false);
        assert_eq!(page.level(), 30);

        let (engine, queue, wakes) = handle(4);
        engine.set_page_mute(true).expect("mute");
        engine.set_page_mute(false).expect("unmute");
        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [Command::PageMute(true), Command::PageMute(false)]
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn the_held_frame_stays_above_until_the_page_has_painted_again() {
        let (engine, _queue, _) = handle(1);
        assert!(engine.held_frame_above() && engine.shows_resumed_picture());

        engine.shown.store(false, Ordering::SeqCst);

        assert!(!engine.shows_resumed_picture());
    }

    #[test]
    fn a_web_page_cannot_be_replaced_in_place_and_has_no_clock() {
        let (engine, _queue, _) = handle(1);

        let error = engine
            .load_source(Path::new("index.html"), &PlaybackSettings::default())
            .expect_err("the service restarts the renderer");

        assert!(matches!(error, EngineError::Unsupported { .. }));
        assert!(engine.clock().is_none());
        assert_eq!(engine.name(), "WebKit");
    }
}
