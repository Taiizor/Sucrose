//! The Portal's side of the service (D-009, D-033): the one registered Portal, its ordered writer, the admission
//! decision for a connecting Portal and the view of the settings it gets.
//!
//! The registry lives on the service's main thread, so two Portals that connect at the same moment are decided in one
//! place: exactly one is registered, the other is told who is open.

use std::fmt;
use std::io;
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::Sender;
use sucrose_config::model::Settings;
use sucrose_core::settings::EngineType;
use sucrose_ipc::{
    Connection, connect,
    portal::{
        DisplayView, Launch, LaunchReply, MAX_PATH_TEXT, PORTAL_PROTOCOL_VERSION, PortalEvent, PortalPage, RuleState,
        RuntimeState,
    },
    protocol::ToService,
};

use crate::service::{OUTGOING_CAPACITY, Offer};

/// The write side of one Portal's connection. Events go into a bounded queue that a writer thread of its own drains,
/// so a Portal that stops reading blocks that thread only, never the main thread (T-03-14). One writer per connection
/// keeps the order of the events.
#[derive(Debug)]
pub struct PortalLink {
    /// Identifies this connection, so a Portal that claims a pid of another one is never taken for it.
    connection: u64,
    /// The pid the Portal reported in its `PortalHello`.
    pid: u32,
    queue: Sender<PortalEvent>,
    /// Ends the connection for every handle of it, when the link was built for a real one.
    closer: Option<Closer>,
}

/// The call that ends a connection; it is not `Debug`, so the link prints only whether it has one.
struct Closer(Box<dyn Fn() + Send + Sync>);

impl fmt::Debug for Closer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Closer")
    }
}

impl PortalLink {
    /// Starts the writer thread `name`, which calls `write` for each queued event and ends when `write` says the
    /// connection is broken or the link is dropped (after sending what was queued).
    pub fn start(
        name: String,
        connection: u64,
        pid: u32,
        mut write: impl FnMut(PortalEvent) -> bool + Send + 'static,
    ) -> io::Result<Self> {
        let (queue, receiver) = crossbeam_channel::bounded::<PortalEvent>(OUTGOING_CAPACITY);
        thread::Builder::new().name(name).spawn(move || {
            while let Ok(event) = receiver.recv() {
                if !write(event) {
                    break;
                }
            }
        })?;
        Ok(Self {
            connection,
            pid,
            queue,
            closer: None,
        })
    }

    /// Gives the link the call that ends its connection ([`PortalLink::close`]).
    #[must_use]
    pub fn with_closer(mut self, close: impl Fn() + Send + Sync + 'static) -> Self {
        self.closer = Some(Closer(Box::new(close)));
        self
    }

    /// The writer of `connection`, a clone of the handle the reader thread keeps. The link also holds one more
    /// clone, which [`PortalLink::close`] uses to end the connection for the reader thread and the Portal too.
    pub fn for_connection(id: u64, pid: u32, mut connection: Connection) -> io::Result<Self> {
        let ender = connection.try_clone().map_err(io::Error::other)?;
        let link = Self::start(format!("portal-writer-{id}"), id, pid, move |event| {
            match connection.send(&event) {
                Ok(()) => true,
                Err(error) => {
                    tracing::warn!(%error, "cannot send an event to the portal, its writer stops");
                    false
                }
            }
        })?;
        Ok(link.with_closer(move || {
            if let Err(error) = ender.disconnect() {
                tracing::debug!(%error, "cannot disconnect the portal connection");
            }
        }))
    }

    /// Ends the connection this link writes to, for every handle of it: the reader thread of the service returns
    /// and the Portal sees its connection end. Without a closer (a link built for a test) it does nothing.
    pub fn close(&self) {
        if let Some(Closer(close)) = &self.closer {
            close();
        }
    }

    /// The connection this link writes to.
    pub fn connection(&self) -> u64 {
        self.connection
    }

    /// The pid the Portal reported.
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Queues `event` without ever waiting. A memory reading that finds the queue full is dropped: the next one
    /// replaces it. Any other event that does is a failure, because the Portal is stuck and losing the event would
    /// leave it showing a wrong state; the connection is given up and the Portal reconnects.
    pub fn offer(&self, event: PortalEvent) -> Offer {
        let skippable = matches!(event, PortalEvent::Memory(_));
        match self.queue.try_send(event) {
            Ok(()) => Offer::Queued,
            Err(crossbeam_channel::TrySendError::Full(_)) if skippable => Offer::Dropped,
            Err(_) => Offer::Failed,
        }
    }
}

/// What the service does with a Portal that says hello.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortalAdmission {
    /// It is the one Portal: register it and send Welcome.
    Register,
    /// Another Portal is registered: tell the newcomer. The registered one is told to focus once the newcomer has
    /// passed on the foreground right (`Launch::ForegroundGranted`).
    AlreadyOpen {
        /// Process id of the registered Portal.
        existing_pid: u32,
    },
    /// The service is stopping: tell it to close.
    Close,
    /// The service cannot talk to it: tell it why.
    Refuse(String),
}

/// Decides what happens to a connecting Portal. `registered` is the pid of the Portal that is registered now.
pub fn accept_portal(registered: Option<u32>, closing: bool, version: u16) -> PortalAdmission {
    if version != PORTAL_PROTOCOL_VERSION {
        return PortalAdmission::Refuse(format!(
            "the portal speaks protocol {version}, this service speaks {PORTAL_PROTOCOL_VERSION}"
        ));
    }
    if closing {
        return PortalAdmission::Close;
    }
    match registered {
        Some(existing_pid) => PortalAdmission::AlreadyOpen { existing_pid },
        None => PortalAdmission::Register,
    }
}

/// The one registered Portal, owned by the main thread.
#[derive(Debug, Default)]
pub struct PortalRegistry {
    registered: Option<PortalLink>,
    /// An event for a Portal that was started for it and has not registered yet, with the moment it was held.
    held: Option<(PortalEvent, Instant)>,
    /// When the service started a Portal with [`EDITOR_ONLY_ARG`] (the tray's Customize Wallpaper) that has not registered
    /// yet: that Portal opens its main window hidden, so the registry counts it as main-window-hidden once it registers.
    editor_only_started: Option<Instant>,
    /// The registered Portal was started editor-only and has not been sent a Focus: its main window is hidden, so the tray's
    /// Open Sucrose and Settings stay enabled and the exit rule still sees a Portal.
    main_hidden: bool,
    /// A Focus asked for while the editor-only Portal was still starting, sent right after the held editor request; the
    /// page a later request named replaces an earlier page.
    held_focus: Option<Option<PortalPage>>,
}

impl PortalRegistry {
    /// The pid of the registered Portal, if one is.
    pub fn registered_pid(&self) -> Option<u32> {
        self.registered.as_ref().map(PortalLink::pid)
    }

    /// Whether `connection` is the registered Portal's.
    pub fn is_registered(&self, connection: u64) -> bool {
        self.registered
            .as_ref()
            .is_some_and(|link| link.connection() == connection)
    }

    /// Whether a registered Portal shows its main window: false for the Portal of an editor-only start until it has been
    /// sent a Focus. The tray greys Open Sucrose and Settings only while this is true.
    pub fn main_window_open(&self) -> bool {
        self.registered.is_some() && !self.main_hidden
    }

    /// Notes that the service started a Portal with [`EDITOR_ONLY_ARG`] at `now`; the Portal that registers within
    /// [`spawn_pending`]'s window is the one it started.
    pub fn expect_editor_only(&mut self, now: Instant) {
        self.editor_only_started = Some(now);
    }

    /// Whether an editor-only Portal was started and is still expected to register.
    pub fn editor_only_pending(&self, now: Instant) -> bool {
        self.registered.is_none() && spawn_pending(self.editor_only_started, now)
    }

    /// Keeps a Focus for the editor-only Portal that is still starting, sent right after its held editor request, so its
    /// main window shows once it registers. A page replaces an earlier page; no page keeps the earlier one. `false` (nothing
    /// is kept) when no editor-only start is pending.
    pub fn hold_focus(&mut self, page: Option<PortalPage>, now: Instant) -> bool {
        if !self.editor_only_pending(now) {
            return false;
        }
        if page.is_some() || self.held_focus.is_none() {
            self.held_focus = Some(page);
        }
        true
    }

    /// Admits or turns away a Portal whose connection is `newcomer`, answering it through its own writer.
    /// `welcome` builds the Welcome event, only when the Portal is registered.
    pub fn admit(
        &mut self,
        newcomer: PortalLink,
        version: u16,
        closing: bool,
        welcome: impl FnOnce() -> PortalEvent,
    ) -> PortalAdmission {
        self.admit_at(newcomer, version, closing, Instant::now(), welcome)
    }

    /// [`PortalRegistry::admit`] at the moment `now`: a Portal that registers while an editor-only start is expected counts
    /// as main-window-hidden, one that registers without that (or after the start's window ran out) is a normal one.
    pub fn admit_at(
        &mut self,
        newcomer: PortalLink,
        version: u16,
        closing: bool,
        now: Instant,
        welcome: impl FnOnce() -> PortalEvent,
    ) -> PortalAdmission {
        let admission = accept_portal(self.registered.as_ref().map(PortalLink::pid), closing, version);
        match &admission {
            PortalAdmission::Register => {
                if newcomer.offer(welcome()) == Offer::Queued {
                    self.registered = Some(newcomer);
                    self.main_hidden = spawn_pending(self.editor_only_started.take(), now);
                } else {
                    tracing::warn!("cannot queue Welcome for a portal, it is not registered");
                }
            }
            PortalAdmission::AlreadyOpen { existing_pid } => {
                newcomer.offer(PortalEvent::AlreadyOpen {
                    existing_pid: *existing_pid,
                });
            }
            PortalAdmission::Close => {
                newcomer.offer(PortalEvent::Close);
            }
            PortalAdmission::Refuse(reason) => {
                newcomer.offer(PortalEvent::Refused { reason: reason.clone() });
            }
        }
        admission
    }

    /// Sends `event` to the registered Portal. A Portal whose queue is full is stuck: its connection is ended, so
    /// the Portal sees it and reconnects and the service's reader thread for it returns (WR-04), and the slot is free
    /// for a Portal that reconnects.
    pub fn send(&mut self, event: PortalEvent) {
        let Some(link) = &self.registered else {
            return;
        };
        // A Focus shows the main window of an editor-only Portal.
        if matches!(event, PortalEvent::Focus { .. }) {
            self.main_hidden = false;
        }
        if link.offer(event) == Offer::Failed {
            tracing::warn!(
                pid = link.pid(),
                "the portal does not keep up or is gone, its connection is ended"
            );
            link.close();
            self.registered = None;
            self.main_hidden = false;
        }
    }

    /// Keeps `event` for the Portal that was started at `now` and has not registered yet, in place of an earlier one: it is
    /// sent right after that Portal's Welcome ([`PortalRegistry::deliver_held`]), which is the first thing the Portal reads.
    pub fn hold(&mut self, event: PortalEvent, now: Instant) {
        self.held = Some((event, now));
    }

    /// Sends the held event, if any, to the Portal that just registered. An event held longer than a Portal is expected to
    /// take to start ([`spawn_pending`]) belongs to a start that failed and is dropped, so a Portal that opens much later
    /// does not act on a click of the past.
    /// A Focus held for an editor-only Portal follows the held event, once, and goes with it when that expired.
    pub fn deliver_held(&mut self, now: Instant) {
        let focus = self.held_focus.take();
        if let Some((event, held_at)) = self.held.take()
            && spawn_pending(Some(held_at), now)
        {
            self.send(event);
            if let Some(page) = focus {
                self.send(PortalEvent::Focus { page });
            }
        }
    }

    /// Forgets a held event and a held Focus, and the editor-only start: the Portal that was started for them could not be
    /// started.
    pub fn drop_held(&mut self) {
        self.held = None;
        self.held_focus = None;
        self.editor_only_started = None;
    }

    /// Forgets the Portal of `connection` once it has gone. `true` when it was the registered one.
    pub fn gone(&mut self, connection: u64) -> bool {
        if self.is_registered(connection) {
            self.registered = None;
            self.main_hidden = false;
            true
        } else {
            false
        }
    }
}

/// `text` cut to [`MAX_PATH_TEXT`] bytes at a character boundary.
pub(crate) fn clip(text: &str) -> String {
    let mut end = text.len().min(MAX_PATH_TEXT);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(..end).unwrap_or_default().to_owned()
}

/// How long a Portal the service just started has to register before the service starts another one for a launcher
/// (T-03-35).
const SPAWN_WINDOW: Duration = Duration::from_secs(10);

/// Whether a Portal started at `spawned` is still expected to register: a launcher that comes now must not start
/// another one.
pub fn spawn_pending(spawned: Option<Instant>, now: Instant) -> bool {
    spawned.is_some_and(|at| now.saturating_duration_since(at) < SPAWN_WINDOW)
}

/// The arguments the Portal starts with for `page`. Chosen here from the enum, never from text a client sent
/// (T-03-34); the Portal reads no argument for the other pages yet.
pub fn portal_args(page: Option<PortalPage>) -> Vec<&'static str> {
    match page {
        Some(PortalPage::General) => vec!["GeneralSetting"],
        Some(PortalPage::Performance) => vec!["PerformanceSetting"],
        Some(PortalPage::Wallpaper) => vec!["WallpaperSetting"],
        Some(PortalPage::Other) => vec!["OtherSetting"],
        Some(PortalPage::System) => vec!["SystemSetting"],
        Some(PortalPage::Update) => vec!["UpdateWindow"],
        Some(PortalPage::Library | PortalPage::Personal) | None => Vec::new(),
    }
}

/// The argument of the Portal the tray starts for Customize Wallpaper: it opens its main window hidden and shows only the
/// properties editor (TRAY-02). A constant chosen here, never text from a request (T-03-34).
pub const EDITOR_ONLY_ARG: &str = "--editor-only";

/// The arguments of an editor-only Portal start: exactly [`EDITOR_ONLY_ARG`] and no page.
pub fn editor_only_args() -> Vec<&'static str> {
    vec![EDITOR_ONLY_ARG]
}

/// How long a second `sucrose` waits for the running service's answer.
const LAUNCH_WAIT: Duration = Duration::from_secs(5);

/// The launcher side of a second `sucrose` (D-12): asks the service on `endpoint` to open or raise the Portal and
/// returns its answer. The exchange runs on a thread of its own because a pipe read has no timeout; a service that
/// does not answer within [`LAUNCH_WAIT`] is an error, never a hang.
pub fn ask_service_to_open_portal(endpoint: &str) -> Result<LaunchReply, String> {
    let (result, answer) = crossbeam_channel::bounded(1);
    let endpoint = endpoint.to_owned();
    thread::Builder::new()
        .name("launcher".to_owned())
        .spawn(move || {
            // The receiver may be gone after a timeout; the answer is then of no use.
            let _ = result.send(exchange(&endpoint));
        })
        .map_err(|error| format!("cannot start the launcher thread: {error}"))?;
    answer
        .recv_timeout(LAUNCH_WAIT)
        .map_err(|_| "the service did not answer in time".to_owned())?
}

/// One request and one reply on a connection of its own.
fn exchange(endpoint: &str) -> Result<LaunchReply, String> {
    let mut connection = connect(endpoint).map_err(|error| format!("cannot reach the service: {error}"))?;
    connection
        .send(&ToService::Launch(Launch::OpenPortal { page: None }))
        .map_err(|error| format!("cannot send the request: {error}"))?;
    let reply = connection
        .recv::<LaunchReply>()
        .map_err(|error| format!("cannot read the answer: {error}"))?;
    if let LaunchReply::PortalRunning { pid } = &reply {
        // This process was just started by the user, so it may hand the foreground to the Portal that is open; the
        // service then tells that Portal to come to the front. A failed grant only means the window may flash instead.
        if let Err(error) = sucrose_platform::allow_set_foreground(*pid) {
            tracing::warn!(%error, pid, "cannot hand the foreground to the Portal");
        }
        connection
            .send(&ToService::Launch(Launch::ForegroundGranted { page: None }))
            .map_err(|error| format!("cannot pass on the foreground: {error}"))?;
    }
    Ok(reply)
}

/// What the service tells the Portal it is doing: the selected theme from the settings, whether a renderer runs, what
/// the fullscreen rule does to the wallpaper, whether the library is being moved and whether the tray exists. It is
/// never written to Sucrose.json (D-23). `displays` is what every monitor shows (D-02).
pub fn runtime_state(
    settings: &Settings,
    running: bool,
    rule: RuleState,
    library_moving: bool,
    tray_visible: bool,
    running_engines: Vec<(String, EngineType)>,
    displays: Vec<DisplayView>,
) -> RuntimeState {
    RuntimeState {
        selected: Some(settings.library.selected.as_str())
            .filter(|selected| !selected.is_empty())
            .map(clip),
        running,
        rule,
        rule_condition: None,
        library_moving,
        tray_visible,
        running_engines,
        displays,
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc, Mutex, PoisonError,
            atomic::{AtomicUsize, Ordering},
        },
        time::{Duration, Instant},
    };

    use sucrose_ipc::portal::MemoryReport;

    use super::*;

    #[test]
    fn a_spawned_portal_is_expected_for_ten_seconds_only() {
        let start = Instant::now();
        assert!(!spawn_pending(None, start));
        assert!(spawn_pending(Some(start), start + Duration::from_secs(9)));
        assert!(!spawn_pending(Some(start), start + Duration::from_secs(10)));
    }

    #[test]
    fn the_portal_argument_comes_from_the_page_enum() {
        assert_eq!(portal_args(None), Vec::<&str>::new());
        assert_eq!(portal_args(Some(PortalPage::Library)), Vec::<&str>::new());
        assert_eq!(portal_args(Some(PortalPage::General)), ["GeneralSetting"]);
        assert_eq!(portal_args(Some(PortalPage::Wallpaper)), ["WallpaperSetting"]);
        assert_eq!(portal_args(Some(PortalPage::Other)), ["OtherSetting"]);
        assert_eq!(portal_args(Some(PortalPage::Performance)), ["PerformanceSetting"]);
        assert_eq!(portal_args(Some(PortalPage::System)), ["SystemSetting"]);
        assert_eq!(portal_args(Some(PortalPage::Update)), ["UpdateWindow"]);
    }

    #[test]
    fn editor_only_argument_is_the_one_constant_vector() {
        assert_eq!(editor_only_args(), ["--editor-only"]);
        assert_eq!(EDITOR_ONLY_ARG, "--editor-only");
        // No page vector carries it, and it carries no page.
        for page in [None, Some(PortalPage::General), Some(PortalPage::Other)] {
            assert!(!portal_args(page).contains(&EDITOR_ONLY_ARG));
        }
    }

    #[test]
    fn editor_only_portal_that_registers_in_time_has_its_main_window_hidden_until_a_focus() {
        let (link, written) = recording_link(1, 100);
        let mut registry = PortalRegistry::default();
        let started = Instant::now();
        assert!(!registry.main_window_open(), "no Portal");
        registry.expect_editor_only(started);
        assert!(registry.editor_only_pending(started + Duration::from_secs(9)));
        assert!(!registry.editor_only_pending(started + Duration::from_secs(10)));

        registry.admit_at(
            link,
            PORTAL_PROTOCOL_VERSION,
            false,
            started + Duration::from_secs(2),
            welcome,
        );

        assert_eq!(registry.registered_pid(), Some(100));
        assert!(!registry.main_window_open(), "only the editor shows");
        assert!(!registry.editor_only_pending(started), "it registered");
        registry.send(open_editor("a"));
        assert!(!registry.main_window_open(), "an editor request keeps it hidden");
        registry.send(PortalEvent::Focus { page: None });
        assert!(registry.main_window_open(), "a Focus shows the main window");
        assert_eq!(
            wait_for(&written, 3),
            [welcome(), open_editor("a"), PortalEvent::Focus { page: None }]
        );
    }

    #[test]
    fn editor_only_expectation_gives_a_normal_portal_when_absent_expired_or_the_portal_is_gone() {
        let started = Instant::now();
        // No expectation: a normal Portal.
        let (link, _written) = recording_link(1, 100);
        let mut registry = PortalRegistry::default();
        registry.admit_at(link, PORTAL_PROTOCOL_VERSION, false, started, welcome);
        assert!(registry.main_window_open());

        // An expectation that ran out before the Portal registered.
        let (link, _written) = recording_link(2, 200);
        let mut registry = PortalRegistry::default();
        registry.expect_editor_only(started);
        registry.admit_at(
            link,
            PORTAL_PROTOCOL_VERSION,
            false,
            started + Duration::from_secs(10),
            welcome,
        );
        assert!(registry.main_window_open(), "the window ran out: a normal Portal");

        // A hidden Portal that went away: the next one is normal, the expectation was used up.
        let (link, _written) = recording_link(3, 300);
        let mut registry = PortalRegistry::default();
        registry.expect_editor_only(started);
        registry.admit_at(link, PORTAL_PROTOCOL_VERSION, false, started, welcome);
        assert!(!registry.main_window_open());
        assert!(registry.gone(3));
        assert!(!registry.main_window_open(), "no Portal");
        let (link, _written) = recording_link(4, 400);
        registry.admit_at(link, PORTAL_PROTOCOL_VERSION, false, started, welcome);
        assert!(registry.main_window_open(), "a normal Portal");
    }

    #[test]
    fn editor_only_focus_asked_for_while_the_portal_starts_follows_the_held_editor_request_once() {
        let (link, written) = recording_link(1, 100);
        let mut registry = PortalRegistry::default();
        let started = Instant::now();
        assert!(!registry.hold_focus(None, started), "no editor-only start is pending");
        registry.expect_editor_only(started);
        registry.hold(open_editor("a"), started);
        assert!(registry.hold_focus(Some(PortalPage::General), started));
        assert!(
            registry.hold_focus(Some(PortalPage::Wallpaper), started),
            "a later page replaces"
        );
        assert!(registry.hold_focus(None, started), "no page keeps the earlier one");

        registry.admit_at(link, PORTAL_PROTOCOL_VERSION, false, started, welcome);
        registry.deliver_held(started + Duration::from_secs(1));

        assert_eq!(
            wait_for(&written, 3),
            [
                welcome(),
                open_editor("a"),
                PortalEvent::Focus {
                    page: Some(PortalPage::Wallpaper)
                }
            ]
        );
        assert!(registry.main_window_open(), "the Focus was sent");
        registry.deliver_held(started + Duration::from_secs(2));
        registry.send(PortalEvent::Close);
        assert_eq!(wait_for(&written, 4)[3], PortalEvent::Close, "the Focus is sent once");
    }

    #[test]
    fn editor_only_held_focus_is_forgotten_with_the_held_event_on_a_failed_start_and_on_expiry() {
        let started = Instant::now();
        let mut registry = PortalRegistry::default();
        registry.expect_editor_only(started);
        registry.hold(open_editor("a"), started);
        registry.hold_focus(None, started);
        registry.drop_held();
        assert!(!registry.editor_only_pending(started));
        let (link, written) = recording_link(1, 100);
        registry.admit_at(link, PORTAL_PROTOCOL_VERSION, false, started, welcome);
        registry.deliver_held(started);
        registry.send(PortalEvent::Close);
        assert_eq!(wait_for(&written, 2), [welcome(), PortalEvent::Close]);
        assert!(registry.main_window_open(), "a failed start leaves no expectation");

        let mut registry = PortalRegistry::default();
        registry.expect_editor_only(started);
        registry.hold(open_editor("old"), started);
        registry.hold_focus(None, started);
        let (link, written) = recording_link(2, 200);
        registry.admit_at(
            link,
            PORTAL_PROTOCOL_VERSION,
            false,
            started + Duration::from_secs(10),
            welcome,
        );
        registry.deliver_held(started + Duration::from_secs(10));
        registry.send(PortalEvent::Close);
        assert_eq!(
            wait_for(&written, 2),
            [welcome(), PortalEvent::Close],
            "expired: nothing is sent"
        );
    }

    fn recording_link(connection: u64, pid: u32) -> (PortalLink, Arc<Mutex<Vec<PortalEvent>>>) {
        let written = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&written);
        let link = PortalLink::start("test-portal-writer".to_owned(), connection, pid, move |event| {
            record.lock().unwrap_or_else(PoisonError::into_inner).push(event);
            true
        })
        .expect("the writer thread starts");
        (link, written)
    }

    fn wait_for(written: &Mutex<Vec<PortalEvent>>, count: usize) -> Vec<PortalEvent> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let events = written.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if events.len() >= count {
                return events;
            }
            assert!(Instant::now() < deadline, "the events were not written");
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// A writer that takes one event and then blocks, like a pipe write to a Portal that does not read.
    struct Gated {
        link: PortalLink,
        holding: crossbeam_channel::Receiver<()>,
        release: Sender<()>,
        written: Arc<Mutex<Vec<PortalEvent>>>,
    }

    fn gated_link() -> Gated {
        let (holding_tx, holding) = crossbeam_channel::unbounded::<()>();
        let (release, release_rx) = crossbeam_channel::unbounded::<()>();
        let written = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&written);
        let link = PortalLink::start("test-portal-writer".to_owned(), 1, 100, move |event| {
            let _ = holding_tx.send(());
            let _ = release_rx.recv();
            record.lock().unwrap_or_else(PoisonError::into_inner).push(event);
            true
        })
        .expect("the writer thread starts");
        Gated {
            link,
            holding,
            release,
            written,
        }
    }

    fn memory() -> PortalEvent {
        PortalEvent::Memory(MemoryReport {
            service: 1,
            renderers: Vec::new(),
            portal: 0,
        })
    }

    #[test]
    fn a_portal_that_does_not_read_never_blocks_the_sender_and_loses_only_memory_events() {
        let Gated {
            link,
            holding,
            release,
            written,
        } = gated_link();
        // The writer takes the first event and is stuck writing it.
        assert_eq!(link.offer(PortalEvent::Focus { page: None }), Offer::Queued);
        holding
            .recv_timeout(Duration::from_secs(5))
            .expect("the writer holds an event");

        for _ in 0..OUTGOING_CAPACITY {
            assert_eq!(link.offer(memory()), Offer::Queued);
        }
        assert_eq!(link.offer(memory()), Offer::Dropped, "a memory reading is skipped");
        assert_eq!(
            link.offer(PortalEvent::Close),
            Offer::Failed,
            "any other event ends the connection"
        );

        // Letting the Portal read again delivers what was queued, in order.
        drop(release);
        let events = wait_for(&written, 1 + OUTGOING_CAPACITY);
        assert_eq!(events.first(), Some(&PortalEvent::Focus { page: None }));
        assert!(events[1..].iter().all(|event| matches!(event, PortalEvent::Memory(_))));
    }

    /// A gated link (see [`gated_link`]) whose closer counts its calls.
    fn gated_link_with_counting_closer() -> (Gated, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let mut gated = gated_link();
        gated.link = gated.link.with_closer(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        (gated, calls)
    }

    #[test]
    fn a_portal_dropped_for_a_full_queue_is_disconnected() {
        let (gated, calls) = gated_link_with_counting_closer();
        let mut registry = PortalRegistry::default();
        assert_eq!(
            registry.admit(gated.link, PORTAL_PROTOCOL_VERSION, false, || PortalEvent::Focus {
                page: None
            }),
            PortalAdmission::Register
        );
        gated
            .holding
            .recv_timeout(Duration::from_secs(5))
            .expect("the writer holds the Welcome");
        for _ in 0..OUTGOING_CAPACITY {
            registry.send(memory());
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0, "a Portal that keeps up is left alone");

        registry.send(PortalEvent::Close);

        assert_eq!(registry.registered_pid(), None, "the registration is dropped");
        assert_eq!(calls.load(Ordering::SeqCst), 1, "the connection was ended once");
        registry.send(PortalEvent::Close);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "nothing is sent to, or ended for, the dropped link"
        );
    }

    #[test]
    fn sending_with_no_portal_disconnects_nothing() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let (link, _written) = recording_link(1, 100);
        let _unregistered = link.with_closer(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let mut registry = PortalRegistry::default();

        registry.send(PortalEvent::Close);

        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    fn open_editor(monitor: &str) -> PortalEvent {
        PortalEvent::OpenEditor {
            monitor_id: monitor.to_owned(),
        }
    }

    #[test]
    fn an_event_held_for_a_starting_portal_is_sent_right_after_its_welcome() {
        let (link, written) = recording_link(1, 100);
        let mut registry = PortalRegistry::default();
        let started = Instant::now();
        registry.hold(open_editor("first"), started);
        registry.hold(open_editor("second"), started);

        assert_eq!(
            registry.admit(link, PORTAL_PROTOCOL_VERSION, false, welcome),
            PortalAdmission::Register
        );
        registry.deliver_held(started + Duration::from_secs(2));

        assert_eq!(
            wait_for(&written, 2),
            [welcome(), open_editor("second")],
            "the Welcome first, then the latest held event, once"
        );
        registry.deliver_held(started + Duration::from_secs(3));
        registry.send(PortalEvent::Close);
        assert_eq!(
            wait_for(&written, 3),
            [welcome(), open_editor("second"), PortalEvent::Close],
            "nothing is held any more"
        );
    }

    #[test]
    fn an_event_held_for_a_portal_that_never_started_is_not_sent_to_a_later_one() {
        let (link, written) = recording_link(1, 100);
        let mut registry = PortalRegistry::default();
        let started = Instant::now();
        registry.hold(open_editor("old"), started);
        registry.admit(link, PORTAL_PROTOCOL_VERSION, false, welcome);

        registry.deliver_held(started + Duration::from_secs(10));
        registry.send(PortalEvent::Close);

        assert_eq!(wait_for(&written, 2), [welcome(), PortalEvent::Close]);

        let (next, next_written) = recording_link(2, 200);
        let mut registry = PortalRegistry::default();
        registry.hold(open_editor("dropped"), started);
        registry.drop_held();
        registry.admit(next, PORTAL_PROTOCOL_VERSION, false, welcome);
        registry.deliver_held(started);
        registry.send(PortalEvent::Close);
        assert_eq!(wait_for(&next_written, 2), [welcome(), PortalEvent::Close]);
    }

    #[test]
    fn a_dropped_portal_frees_the_slot_for_one_new_portal() {
        let (gated, _calls) = gated_link_with_counting_closer();
        let mut registry = PortalRegistry::default();
        registry.admit(gated.link, PORTAL_PROTOCOL_VERSION, false, || PortalEvent::Focus {
            page: None,
        });
        gated
            .holding
            .recv_timeout(Duration::from_secs(5))
            .expect("the writer holds the Welcome");
        for _ in 0..=OUTGOING_CAPACITY {
            registry.send(memory());
        }
        registry.send(PortalEvent::Close);
        let (next, _written) = recording_link(2, 200);

        let admission = registry.admit(next, PORTAL_PROTOCOL_VERSION, false, welcome);

        assert_eq!(admission, PortalAdmission::Register);
        assert_eq!(registry.registered_pid(), Some(200));
    }

    #[test]
    fn a_broken_connection_fails_every_later_offer() {
        let link =
            PortalLink::start("test-portal-writer".to_owned(), 1, 100, |_| false).expect("the writer thread starts");
        assert_eq!(link.offer(PortalEvent::Close), Offer::Queued);

        let deadline = Instant::now() + Duration::from_secs(5);
        while link.offer(PortalEvent::Close) != Offer::Failed {
            assert!(Instant::now() < deadline, "the broken link kept accepting events");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn welcome() -> PortalEvent {
        PortalEvent::Close
    }

    #[test]
    fn accept_portal_registers_the_first_portal() {
        assert_eq!(
            accept_portal(None, false, PORTAL_PROTOCOL_VERSION),
            PortalAdmission::Register
        );
    }

    #[test]
    fn accept_portal_tells_a_second_portal_who_is_open() {
        assert_eq!(
            accept_portal(Some(4242), false, PORTAL_PROTOCOL_VERSION),
            PortalAdmission::AlreadyOpen { existing_pid: 4242 }
        );
    }

    #[test]
    fn accept_portal_closes_a_portal_that_connects_while_the_service_stops() {
        assert_eq!(
            accept_portal(None, true, PORTAL_PROTOCOL_VERSION),
            PortalAdmission::Close
        );
        assert_eq!(
            accept_portal(Some(1), true, PORTAL_PROTOCOL_VERSION),
            PortalAdmission::Close
        );
    }

    #[test]
    fn accept_portal_refuses_another_protocol_version() {
        let admission = accept_portal(None, false, PORTAL_PROTOCOL_VERSION + 1);

        assert!(matches!(admission, PortalAdmission::Refuse(_)), "{admission:?}");
    }

    #[test]
    fn the_registry_registers_one_portal_and_turns_the_second_away_without_focusing_the_first() {
        let mut registry = PortalRegistry::default();
        let (first, first_written) = recording_link(1, 100);
        let (second, second_written) = recording_link(2, 200);

        let one = registry.admit(first, PORTAL_PROTOCOL_VERSION, false, || PortalEvent::Close);
        let two = registry.admit(second, PORTAL_PROTOCOL_VERSION, false, welcome);

        assert_eq!(one, PortalAdmission::Register);
        assert_eq!(two, PortalAdmission::AlreadyOpen { existing_pid: 100 });
        assert!(registry.is_registered(1));
        assert!(!registry.is_registered(2));
        assert_eq!(
            wait_for(&second_written, 1),
            [PortalEvent::AlreadyOpen { existing_pid: 100 }]
        );
        // The first Portal is only told to focus after the newcomer passed on the foreground right.
        assert_eq!(wait_for(&first_written, 1), [PortalEvent::Close]);
    }

    #[test]
    fn a_registered_portal_that_goes_frees_the_place_for_the_next() {
        let mut registry = PortalRegistry::default();
        let (first, _) = recording_link(1, 100);
        registry.admit(first, PORTAL_PROTOCOL_VERSION, false, welcome);

        assert!(!registry.gone(2), "another connection's end changes nothing");
        assert!(registry.gone(1));

        let (next, _) = recording_link(3, 100);
        assert_eq!(
            registry.admit(next, PORTAL_PROTOCOL_VERSION, false, welcome),
            PortalAdmission::Register
        );
    }

    #[test]
    fn a_portal_that_connects_while_the_service_stops_gets_close_not_welcome() {
        let mut registry = PortalRegistry::default();
        let (link, written) = recording_link(1, 100);

        let admission = registry.admit(link, PORTAL_PROTOCOL_VERSION, true, || {
            panic!("Welcome must not be built while the service stops")
        });

        assert_eq!(admission, PortalAdmission::Close);
        assert!(!registry.is_registered(1));
        assert_eq!(wait_for(&written, 1), [PortalEvent::Close]);
    }

    #[test]
    fn a_portal_with_another_protocol_version_is_told_why() {
        let mut registry = PortalRegistry::default();
        let (link, written) = recording_link(1, 100);

        registry.admit(link, PORTAL_PROTOCOL_VERSION + 1, false, welcome);

        let events = wait_for(&written, 1);
        assert!(matches!(events.as_slice(), [PortalEvent::Refused { .. }]), "{events:?}");
        assert!(!registry.is_registered(1));
    }

    #[test]
    fn the_runtime_state_names_the_selected_theme() {
        let mut settings = Settings::default();
        settings.library.selected = "abc".to_owned();

        let runtime = runtime_state(&settings, true, RuleState::None, false, false, Vec::new(), Vec::new());

        assert_eq!(runtime.selected.as_deref(), Some("abc"));
        assert!(runtime.running && !runtime.tray_visible);
    }

    #[test]
    fn the_runtime_state_carries_the_engines_that_run() {
        let settings = Settings::default();
        let running = vec![("DISPLAY1".to_owned(), EngineType::CefSharpLive)];

        let runtime = runtime_state(
            &settings,
            true,
            RuleState::None,
            false,
            false,
            running.clone(),
            Vec::new(),
        );

        assert_eq!(runtime.running_engines, running);
    }

    #[test]
    fn the_runtime_state_says_when_the_library_moves() {
        let settings = Settings::default();

        assert!(runtime_state(&settings, false, RuleState::None, true, false, Vec::new(), Vec::new()).library_moving);
        assert!(!runtime_state(&settings, false, RuleState::None, false, false, Vec::new(), Vec::new()).library_moving);
    }

    #[test]
    fn no_selected_theme_is_none() {
        let settings = Settings::default();

        assert_eq!(
            runtime_state(&settings, false, RuleState::None, false, false, Vec::new(), Vec::new()).selected,
            None
        );
    }

    #[test]
    fn events_are_written_in_the_order_they_were_offered() {
        let (link, written) = recording_link(1, 100);
        let sent = [
            PortalEvent::Focus { page: None },
            PortalEvent::Memory(MemoryReport {
                service: 1,
                renderers: Vec::new(),
                portal: 0,
            }),
            PortalEvent::Close,
        ];

        for event in sent.clone() {
            assert_eq!(link.offer(event), Offer::Queued);
        }

        assert_eq!(wait_for(&written, sent.len()), sent);
    }
}
