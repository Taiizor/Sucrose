//! The on-demand data hub (D-24, D-008): the service module that samples system data for web wallpapers. A renderer
//! whose page needs data says which groups (`DataWanted`); the hub exists only while at least one running renderer
//! wants a group, samples only the wanted groups (one collector per group, whoever else wants it), and ends when the
//! last such renderer does. It never reads the performance-counter setting: web data no longer follows it. The capture
//! of the Audio group runs only while the person allows it (`permissions.rs`).

#[cfg(not(windows))]
use std::path::Path;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, bounded};
use serde_json::Value;
use sucrose_core::compatible::DataGroup;
use sucrose_ipc::blob::BLOB_MAX;
use sucrose_platform::{PermissionState, PlatformError};
use sucrose_sysinfo::{
    AudioCapture, GraphicSampler, MediaSession, NetworkReading, Pinger, ProcessorSampler, StorageSampler, SysInfoError,
    ThroughputSampler,
};

use crate::{
    modules::{module_off, start_module},
    permissions::{AudioGate, GateStep, LookAgain, PermissionSource},
    signals::graphic_targets,
};

const _: () = assert!(
    sucrose_sysinfo::THUMBNAIL_TEXT_MAX <= BLOB_MAX,
    "the album art of the media session must fit one IPC blob"
);

/// The hub's tick: the legacy Backgroundog timer, which refreshes the Date group every time.
pub const TICK: Duration = Duration::from_millis(100);

/// How a snapshot offered to a renderer ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// Queued for the renderer.
    Sent,
    /// The renderer's queue is full: the snapshot is dropped and the next tick sends a fresh one, so the hub never
    /// waits for a renderer that is behind (T-04-24).
    Dropped,
    /// The renderer has no connection (any more).
    Gone,
}

/// Reads one group; `None` when this build has no provider for it or the OS gave nothing. The text is the group's JSON.
pub type Sampler = Arc<dyn Fn(DataGroup) -> Option<String> + Send + Sync>;

/// Offers the snapshots of one tick to the renderer of a slot.
pub type Deliver = Arc<dyn Fn(u8, Vec<(DataGroup, String)>) -> Delivery + Send + Sync>;

/// Tells the sampler that no running page wants `group` any more, so it can let go of what it holds for it (an open
/// performance-counter query, a cached read).
pub type Release = Arc<dyn Fn(DataGroup) + Send + Sync>;

/// Takes the album art of the current track as the text of `ThumbnailString` when the track changed since the last call
/// (empty text when the track has none); `None` while nothing changed.
pub type TakeThumbnail = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// Offers the art `bytes` of blob `id` to the renderer of a slot as chunks through its writer queue, never waiting for it.
/// Chunks are not droppable like a snapshot: a full queue is [`Delivery::Dropped`] and the hub offers the art again with a
/// new id on the next tick.
pub type DeliverBlob = Arc<dyn Fn(u8, u32, &[u8]) -> Delivery + Send + Sync>;

/// How the album art travels: where the hub takes a changed thumbnail from and how it reaches a renderer (WAPI-06).
#[derive(Clone)]
pub struct Thumbnails {
    /// The source of a changed thumbnail.
    pub take: TakeThumbnail,
    /// The delivery of one thumbnail to a renderer.
    pub deliver: DeliverBlob,
}

/// How many ticks pass between two readings of `group`: the legacy rates (Date every tick, the performance groups once
/// a second, the battery every two seconds). Bios and Motherboard are read from WMI once and kept by the sampler, so
/// asking for them every second costs a copy of a cached text; asking less often would make a page that starts later
/// wait for them.
#[must_use]
pub fn every_ticks(group: DataGroup) -> u64 {
    match group {
        DataGroup::Date | DataGroup::Audio => 1,
        DataGroup::Memory
        | DataGroup::Processor
        | DataGroup::Graphic
        | DataGroup::Network
        | DataGroup::Storage
        | DataGroup::Bios
        | DataGroup::Motherboard => 10,
        DataGroup::Battery => 20,
    }
}

/// What one renderer asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wanted {
    /// The process that asked; an exit of an older process of the same slot does not remove a newer entry.
    pid: u32,
    groups: Vec<DataGroup>,
}

type Shared = Arc<Mutex<BTreeMap<u8, Wanted>>>;

fn lock(wanted: &Shared) -> MutexGuard<'_, BTreeMap<u8, Wanted>> {
    wanted.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The running hub: a worker thread that ticks until the hub is dropped.
pub struct DataHub {
    /// Dropping it ends the worker's wait.
    stop: Option<Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl DataHub {
    /// Starts the worker.
    fn start(
        wanted: Shared,
        sample: Sampler,
        deliver: Deliver,
        thumbnails: Option<Thumbnails>,
    ) -> std::io::Result<Self> {
        let (stop, stopped) = bounded::<()>(0);
        let worker = thread::Builder::new()
            .name("data-hub".to_owned())
            .spawn(move || run(&wanted, &stopped, &sample, &deliver, thumbnails.as_ref()))?;
        tracing::info!("data hub started");
        Ok(Self {
            stop: Some(stop),
            worker: Some(worker),
        })
    }
}

impl Drop for DataHub {
    fn drop(&mut self) {
        // Closing the channel wakes the worker at once; the join ends the thread before the module is gone.
        drop(self.stop.take());
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            tracing::error!("the data hub worker panicked");
        }
        tracing::info!("data hub stopped");
    }
}

/// The worker: one pass per [`TICK`] until the stop channel closes.
fn run(wanted: &Shared, stopped: &Receiver<()>, sample: &Sampler, deliver: &Deliver, thumbnails: Option<&Thumbnails>) {
    let mut tick: u64 = 0;
    let mut state = PassState::default();
    let mut next = Instant::now() + TICK;
    loop {
        match stopped.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
        }
        // A slow pass skips the ticks it missed instead of catching up in a burst.
        next = (next + TICK).max(Instant::now());
        let slots: Vec<(u8, Vec<DataGroup>)> = lock(wanted)
            .iter()
            .map(|(slot, entry)| (*slot, entry.groups.clone()))
            .collect();
        pass(tick, &slots, sample, deliver, thumbnails, &mut state);
        tick = tick.wrapping_add(1);
    }
}

/// What the worker keeps from one pass to the next.
#[derive(Default)]
struct PassState {
    /// The groups that already logged that this build has no data for them.
    missing: HashSet<DataGroup>,
    thumbnail: ThumbnailState,
}

/// The album art being delivered: the current text as bytes under a blob id, and the slots that already got it.
#[derive(Default)]
struct ThumbnailState {
    /// The id of the newest blob; a new art or a retry takes the next one.
    last_id: u32,
    current: Option<(u32, Vec<u8>)>,
    served: HashSet<u8>,
}

/// Delivers the album art to the renderers whose page wants Audio. A changed thumbnail goes to every such renderer; one that
/// asks later (a page that started while the track plays) gets the art it missed; a queue that was full gets it again
/// with a new id. Nothing is held while no page wants Audio (T-04-64). Chunks go out before the pass's Data batch.
fn serve_thumbnails(slots: &[(u8, Vec<DataGroup>)], thumbnails: &Thumbnails, state: &mut ThumbnailState) {
    let audio_slots: Vec<u8> = slots
        .iter()
        .filter(|(_, groups)| groups.contains(&DataGroup::Audio))
        .map(|(slot, _)| *slot)
        .collect();
    if audio_slots.is_empty() {
        state.current = None;
        state.served.clear();
        return;
    }
    if let Some(text) = (thumbnails.take)() {
        let mut bytes = text.into_bytes();
        // The media session's art already fits (THUMBNAIL_TEXT_MAX); this guard only keeps a payload that the chunks would
        // refuse from going out as nothing.
        if bytes.len() > BLOB_MAX {
            tracing::warn!(
                size = bytes.len(),
                "the album art is too large for the renderer, the page gets none"
            );
            bytes.clear();
        }
        state.last_id = state.last_id.wrapping_add(1);
        tracing::debug!(size = bytes.len(), "album art taken");
        state.current = Some((state.last_id, bytes));
        state.served.clear();
    }
    state.served.retain(|slot| audio_slots.contains(slot));
    let Some((id, bytes)) = state.current.as_mut() else {
        return;
    };
    let mut retried = false;
    for slot in audio_slots {
        if state.served.contains(&slot) {
            continue;
        }
        match (thumbnails.deliver)(slot, *id, bytes) {
            Delivery::Sent => {
                state.served.insert(slot);
            }
            Delivery::Dropped => {
                tracing::debug!(slot, "a renderer's queue is full, the album art is offered again");
                retried = true;
            }
            Delivery::Gone => {}
        }
    }
    if retried {
        // A renderer that got part of the chunks drops that blob; the next offer is a blob of its own.
        state.last_id = state.last_id.wrapping_add(1);
        *id = state.last_id;
        state.served.clear();
    }
}

/// One pass: reads each group some slot wants and that is due this tick once, then offers every slot the snapshots of
/// its own groups, slots in order, so each renderer sees the snapshots in the order they were taken.
fn pass(
    tick: u64,
    slots: &[(u8, Vec<DataGroup>)],
    sample: &Sampler,
    deliver: &Deliver,
    thumbnails: Option<&Thumbnails>,
    state: &mut PassState,
) {
    let mut snapshots: HashMap<DataGroup, String> = HashMap::new();
    for group in DataGroup::ALL {
        let wanted = slots.iter().any(|(_, groups)| groups.contains(&group));
        if !wanted || !tick.is_multiple_of(every_ticks(group)) {
            continue;
        }
        match sample(group) {
            Some(text) => {
                snapshots.insert(group, text);
            }
            None => {
                if state.missing.insert(group) {
                    tracing::debug!(?group, "no data for this group on this build, it is skipped");
                }
            }
        }
    }
    if let Some(thumbnails) = thumbnails {
        serve_thumbnails(slots, thumbnails, &mut state.thumbnail);
    }
    for (slot, groups) in slots {
        let batch: Vec<(DataGroup, String)> = DataGroup::ALL
            .into_iter()
            .filter(|group| groups.contains(group))
            .filter_map(|group| snapshots.get(&group).map(|text| (group, text.clone())))
            .collect();
        if batch.is_empty() {
            continue;
        }
        match deliver(*slot, batch) {
            Delivery::Sent => {}
            Delivery::Dropped => tracing::debug!(slot, "a renderer is behind, this data snapshot is dropped"),
            Delivery::Gone => tracing::debug!(slot, "a renderer has no connection, its data snapshot is dropped"),
        }
    }
}

/// The service's side of the hub: who wants what, and the hub that exists exactly while somebody does.
pub struct DataModule {
    wanted: Shared,
    hub: Option<DataHub>,
    sample: Sampler,
    deliver: Deliver,
    /// Called for a group when the last page that wanted it is gone, and for every group when the hub stops.
    release: Option<Release>,
    /// Where the album art comes from and how it reaches a renderer; without it no art is delivered.
    thumbnails: Option<Thumbnails>,
    /// The groups some renderer wanted at the last change, to see which ones were dropped.
    held: HashSet<DataGroup>,
}

impl DataModule {
    /// A module with no hub: nothing runs until a renderer wants data.
    pub fn new(sample: Sampler, deliver: Deliver) -> Self {
        module_off("data hub");
        Self {
            wanted: Shared::default(),
            hub: None,
            sample,
            deliver,
            release: None,
            thumbnails: None,
            held: HashSet::new(),
        }
    }

    /// Sets what is told when a group is no longer wanted.
    #[must_use]
    pub fn with_release(mut self, release: Release) -> Self {
        self.release = Some(release);
        self
    }

    /// Sets how the album art of the Audio group is taken and delivered (WAPI-06).
    #[must_use]
    pub fn with_thumbnails(mut self, thumbnails: Thumbnails) -> Self {
        self.thumbnails = Some(thumbnails);
        self
    }

    /// The renderer `pid` of `slot` needs `groups` (an empty list needs nothing). Starts the hub when it is the first.
    pub fn want(&mut self, slot: u8, pid: u32, groups: &[DataGroup]) {
        let mut unique: Vec<DataGroup> = Vec::new();
        for group in groups {
            if !unique.contains(group) {
                unique.push(*group);
            }
        }
        if unique.is_empty() {
            self.release(slot, Some(pid));
            return;
        }
        tracing::debug!(slot, pid, groups = ?unique, "a renderer wants data");
        lock(&self.wanted).insert(slot, Wanted { pid, groups: unique });
        self.follow();
    }

    /// The renderer of `slot` ended or reconnected: its groups are no longer wanted. With `pid` only the entry of that
    /// process goes, so the exit of a replaced renderer leaves its replacement alone. Stops the hub with the last one.
    pub fn release(&mut self, slot: u8, pid: Option<u32>) {
        {
            let mut wanted = lock(&self.wanted);
            if wanted
                .get(&slot)
                .is_some_and(|entry| pid.is_none_or(|pid| entry.pid == pid))
            {
                wanted.remove(&slot);
            }
        }
        self.follow();
    }

    /// Whether the page of some renderer wants `group` now.
    #[must_use]
    pub fn wants(&self, group: DataGroup) -> bool {
        lock(&self.wanted).values().any(|entry| entry.groups.contains(&group))
    }

    /// Whether the hub exists.
    #[cfg(test)]
    #[must_use]
    pub fn running(&self) -> bool {
        self.hub.is_some()
    }

    /// Starts or stops the hub to match whether any renderer wants data.
    fn follow(&mut self) {
        let wanted_groups: HashSet<DataGroup> = lock(&self.wanted)
            .values()
            .flat_map(|entry| entry.groups.iter().copied())
            .collect();
        let any_wanted = !wanted_groups.is_empty();
        match (any_wanted, self.hub.is_some()) {
            (true, false) => {
                let (wanted, sample, deliver, thumbnails) = (
                    Arc::clone(&self.wanted),
                    Arc::clone(&self.sample),
                    Arc::clone(&self.deliver),
                    self.thumbnails.clone(),
                );
                self.hub = start_module("data hub", any_wanted, || {
                    DataHub::start(wanted, sample, deliver, thumbnails).map_err(|error| PlatformError::Failed {
                        context: "data hub",
                        message: error.to_string(),
                    })
                });
            }
            (false, true) => {
                // Dropping the hub joins its worker, so nothing samples while the groups are let go below.
                self.hub = None;
                module_off("data hub");
                self.release_groups(DataGroup::ALL);
                self.held.clear();
            }
            _ => {}
        }
        // A group whose last page went while the hub goes on (a page that needed only the date stays): the sampler lets
        // go of it now. A pass that began before this change can still read it once more; the release when the hub
        // stops catches that.
        let dropped: Vec<DataGroup> = self.held.difference(&wanted_groups).copied().collect();
        self.release_groups(dropped);
        self.held = wanted_groups;
    }

    fn release_groups(&self, groups: impl IntoIterator<Item = DataGroup>) {
        if let Some(release) = &self.release {
            for group in groups {
                release(group);
            }
        }
    }
}

/// The settings the groups of the hub depend on, shared with the service, which updates them when a setting changes (the
/// hub never reads the settings file itself).
#[derive(Debug, Clone, Default)]
pub struct DataSettings {
    graphic_adapter: Arc<Mutex<String>>,
    /// The stored `NetworkAdapter` and `PingType`.
    network: Arc<Mutex<(String, String)>>,
}

impl DataSettings {
    /// The stored `NetworkAdapter` and `PingType`: the adapter the Network group measures (empty for the first one) and
    /// the host it pings.
    pub fn set_network(&self, adapter: &str, ping_type: &str) {
        let mut stored = self.network.lock().unwrap_or_else(PoisonError::into_inner);
        if stored.0 != adapter || stored.1 != ping_type {
            *stored = (adapter.to_owned(), ping_type.to_owned());
        }
    }

    /// The stored `GraphicAdapter`: the adapter the Graphic group measures; empty for the first hardware adapter.
    pub fn set_graphic_adapter(&self, name: &str) {
        let mut stored = self.graphic_adapter.lock().unwrap_or_else(PoisonError::into_inner);
        if *stored != name {
            name.clone_into(&mut stored);
        }
    }

    fn network(&self) -> (String, String) {
        self.network.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn graphic_adapter(&self) -> String {
        self.graphic_adapter
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// How long a source that failed (WMI unavailable, a counter missing) is left alone before the next attempt.
const RETRY_AFTER: Duration = Duration::from_secs(60);

/// Starts the capture of the Audio group: [`AudioCapture::start`], or a count of its calls in a test.
pub type StartCapture = Box<dyn FnMut() -> Result<AudioCapture, SysInfoError> + Send>;

/// Hears the state of the sound permission: at the first reading after each look and at each change. `None` when the OS
/// gives no answer. It must not wait: it is called under the sampler's lock.
pub type TellPermission = Box<dyn Fn(Option<PermissionState>) + Send>;

/// What the hub asks of a media session.
trait Media: Send {
    fn fields(&self) -> serde_json::Map<String, Value>;
    fn thumbnail_if_changed(&self) -> Option<String>;
    /// Why the way to the session turned out to be closed, once it did.
    fn closed(&self) -> Option<String>;
}

impl Media for MediaSession {
    fn fields(&self) -> serde_json::Map<String, Value> {
        MediaSession::fields(self)
    }

    fn thumbnail_if_changed(&self) -> Option<String> {
        MediaSession::thumbnail_if_changed(self)
    }

    fn closed(&self) -> Option<String> {
        MediaSession::closed(self)
    }
}

/// Starts the media session of the Audio group: [`start_media`], or a fake in a test.
type StartMedia = Box<dyn FnMut() -> Result<Box<dyn Media>, SysInfoError> + Send>;

/// Whether the player of the process `pid` that macOS names with the app `bundle` is Sucrose itself (06-CONTEXT D-64
/// (8)). `bundle` is the parent application's where there is one, so the app is known by its own id and a video in Safari
/// stays Safari's although a WebKit process plays it. Only a player without an app (CEF's renderer in a development
/// build) or with one of WebKit's own is looked up among `own_processes`, which can take as long as Core Audio does.
#[cfg(any(target_os = "macos", test))]
fn is_own_player(pid: u32, bundle: &str, own_processes: impl FnOnce() -> Vec<u32>) -> bool {
    // The app's helpers, CEF's among them, carry its id with more behind it.
    let ours = bundle
        .strip_prefix(sucrose_platform::autostart::APP_BUNDLE_ID)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
    ours || ((bundle.is_empty() || bundle.starts_with("com.apple.WebKit.")) && own_processes().contains(&pid))
}

/// What the sampler holds for one group that needs more than a single call.
enum Held<T> {
    /// Nothing yet: the next reading creates it.
    Empty,
    Ready(T),
    /// The source failed at this time; the group reports its legacy default until the retry.
    Failed(Instant),
    /// The way to the source does not exist here: nothing is tried again until the group is released.
    Off,
}

impl<T> Held<T> {
    /// Whether a reading may try the source now.
    fn may_try(&self) -> bool {
        match self {
            Self::Empty => true,
            Self::Ready(_) | Self::Off => false,
            Self::Failed(at) => at.elapsed() >= RETRY_AFTER,
        }
    }
}

/// Starts the media session of the Audio group, where the OS has a way to it. Windows asks its session manager and waits
/// for it; macOS starts a worker and waits for nothing, and that worker says in the log once the way is open.
fn start_media() -> Result<Box<dyn Media>, SysInfoError> {
    if !sucrose_platform::current().capabilities().media_session {
        return Err(SysInfoError::Unsupported("the media session"));
    }
    #[cfg(windows)]
    let session = {
        let session = MediaSession::start()?;
        tracing::info!("media session followed");
        session
    };
    #[cfg(not(windows))]
    let session = {
        let program = std::env::current_exe().map_err(|error| SysInfoError::Os {
            call: "current_exe",
            message: error.to_string(),
        })?;
        let folder = program.parent().unwrap_or(Path::new("."));
        // D-64 (8): a wallpaper of Sucrose is never the player. Asked on the session's own thread, with no lock held.
        #[cfg(target_os = "macos")]
        let own = |pid: u32, bundle: &str| {
            is_own_player(
                pid,
                bundle,
                || sucrose_platform::own_sound_processes(std::process::id()),
            )
        };
        #[cfg(not(target_os = "macos"))]
        let own = |_: u32, _: &str| false;
        MediaSession::start_following(folder, Arc::new(own))?
    };
    Ok(Box::new(session))
}

/// What the Network group holds while a page wants it: the selected adapter with its throughput counters, and the pinger of
/// the stored host (its own thread, so a slow ping never delays a reading). Both go when the last page that wants the group
/// is gone.
struct NetworkState {
    /// The stored adapter and ping host this was made for: another pair makes a new state.
    made_for: (String, String),
    /// The effective adapter name: the stored one when the machine lists it, else the first listed one. A sampler that
    /// finds the adapter itself ([`sucrose_sysinfo::SAMPLER_FINDS_ADAPTER`]) says the name instead.
    adapter: String,
    /// Whether the machine lists the adapter.
    found: bool,
    throughput: Option<ThroughputSampler>,
    pinger: Option<Pinger>,
}

/// What the system sampler keeps between readings: the processor counters (open while a page wants the Processor group),
/// the GPU counters of the selected adapter (open while a page wants the Graphic group),
/// the loopback capture of the Audio group (open while a page wants Audio), the BIOS and motherboard texts (read once from
/// WMI) and which groups already logged a failure.
struct SystemState {
    processor: Held<ProcessorSampler>,
    /// The GPU counters of the selected adapter, open while a page wants the Graphic group.
    graphic: Held<GraphicSampler>,
    /// The stored adapter name the held graphics sampler was made for: another name makes a new sampler.
    graphic_for: String,
    /// The throughput counters and the pinger of the Network group, open while a page wants it.
    network: Held<NetworkState>,
    /// The disk counters and the drive list of the Storage group, open while a page wants it.
    storage: Held<StorageSampler>,
    settings: DataSettings,
    audio: Held<AudioCapture>,
    /// Whether the person allows the capture (D-10); asked before each reading of the Audio group.
    gate: AudioGate,
    tell: TellPermission,
    start_capture: StartCapture,
    /// The current media session, open while a page wants Audio next to the capture; it fills the media keys.
    media: Held<Box<dyn Media>>,
    start_media: StartMedia,
    /// The cover a session that turned out to be closed had not handed over yet.
    last_cover: Option<String>,
    bios: Held<Value>,
    motherboard: Held<Value>,
    logged: HashSet<DataGroup>,
}

impl SystemState {
    #[cfg(test)]
    fn new() -> Self {
        Self::with_settings(DataSettings::default())
    }

    /// A sampler that never asks the OS for a permission.
    #[cfg(test)]
    fn with_settings(settings: DataSettings) -> Self {
        Self::with_permission(settings, silent_source(), Box::new(|_| {}))
    }

    fn with_permission(settings: DataSettings, source: PermissionSource, tell: TellPermission) -> Self {
        Self {
            processor: Held::Empty,
            graphic: Held::Empty,
            graphic_for: String::new(),
            network: Held::Empty,
            storage: Held::Empty,
            settings,
            audio: Held::Empty,
            gate: AudioGate::new(source),
            tell,
            start_capture: Box::new(AudioCapture::start),
            media: Held::Empty,
            start_media: Box::new(start_media),
            last_cover: None,
            bios: Held::Empty,
            motherboard: Held::Empty,
            logged: HashSet::new(),
        }
    }

    /// Logs the first failure of `group` and stays quiet about the repeats; the group then reports its default.
    fn failed(&mut self, group: DataGroup, error: &SysInfoError) {
        if self.logged.insert(group) {
            tracing::warn!(?group, %error, "the data group cannot be read, a page gets its empty default");
        }
    }

    /// Reads `group`. `None` when this build has no provider for it; a provider that fails gives the group's legacy
    /// default (`State` false and empty values) and is logged once.
    fn read(&mut self, group: DataGroup) -> Option<Value> {
        match group {
            DataGroup::Date => self.plain(group, sucrose_sysinfo::date_snapshot(), None),
            DataGroup::Memory => self.plain(
                group,
                sucrose_sysinfo::memory_snapshot(),
                Some(sucrose_sysinfo::memory_unavailable()),
            ),
            DataGroup::Processor => self.processor(),
            DataGroup::Graphic => self.graphic(),
            DataGroup::Network => self.network(),
            DataGroup::Storage => self.storage(),
            // Nothing is held between readings: the sources are read when a page asks and not at all otherwise (D-24).
            DataGroup::Battery => self.plain(
                group,
                sucrose_sysinfo::read_power_sources().map(|sources| sucrose_sysinfo::battery_snapshot(&sources)),
                Some(sucrose_sysinfo::battery_unavailable()),
            ),
            DataGroup::Audio => self.audio(),
            DataGroup::Bios => {
                let mut held = std::mem::replace(&mut self.bios, Held::Empty);
                let value = self.once(
                    group,
                    &mut held,
                    sucrose_sysinfo::bios_snapshot,
                    sucrose_sysinfo::bios_unavailable,
                );
                self.bios = held;
                value
            }
            DataGroup::Motherboard => {
                let mut held = std::mem::replace(&mut self.motherboard, Held::Empty);
                let value = self.once(
                    group,
                    &mut held,
                    sucrose_sysinfo::motherboard_snapshot,
                    sucrose_sysinfo::motherboard_unavailable,
                );
                self.motherboard = held;
                value
            }
        }
    }

    /// A group read by one call every time. `default` is what a page gets when the call fails; without one the group
    /// is skipped.
    fn plain(
        &mut self,
        group: DataGroup,
        snapshot: Result<Value, SysInfoError>,
        default: Option<Value>,
    ) -> Option<Value> {
        match snapshot {
            Ok(value) => Some(value),
            Err(SysInfoError::Unsupported(what)) => {
                tracing::debug!(?group, what, "the data group has no provider on this OS");
                None
            }
            Err(error) => {
                self.failed(group, &error);
                default
            }
        }
    }

    /// A group read from WMI once and kept: a success is kept for the life of the hub, a failure for [`RETRY_AFTER`].
    fn once(
        &mut self,
        group: DataGroup,
        held: &mut Held<Value>,
        read: fn() -> Result<Value, SysInfoError>,
        unavailable: fn() -> Value,
    ) -> Option<Value> {
        if held.may_try() {
            match read() {
                Ok(value) => *held = Held::Ready(value),
                Err(SysInfoError::Unsupported(what)) => {
                    tracing::debug!(?group, what, "the data group has no provider on this OS");
                    return None;
                }
                Err(error) => {
                    self.failed(group, &error);
                    *held = Held::Failed(Instant::now());
                }
            }
        }
        match held {
            Held::Ready(value) => Some(value.clone()),
            _ => Some(unavailable()),
        }
    }

    /// The Processor group: the counters are opened by the first reading and kept until the group is released.
    fn processor(&mut self) -> Option<Value> {
        if self.processor.may_try() {
            match ProcessorSampler::new() {
                Ok(mut sampler) => {
                    if let Some(error) = sampler.info_error() {
                        self.failed(DataGroup::Processor, &error);
                    }
                    self.processor = Held::Ready(sampler);
                }
                Err(SysInfoError::Unsupported(what)) => {
                    tracing::debug!(group = ?DataGroup::Processor, what, "the data group has no provider on this OS");
                    return None;
                }
                Err(error) => {
                    self.failed(DataGroup::Processor, &error);
                    self.processor = Held::Failed(Instant::now());
                }
            }
        }
        match &mut self.processor {
            Held::Ready(sampler) => Some(sampler.sample()),
            _ => Some(sucrose_sysinfo::processor_unavailable()),
        }
    }

    /// The Graphic group: the counters of the selected adapter are opened by the first reading and kept until the group is
    /// released. The adapter is the stored one when the machine has it, else the first hardware adapter; a changed setting
    /// makes a new sampler. Nothing is sampled while no page wants the group (D-24).
    fn graphic(&mut self) -> Option<Value> {
        let stored = self.settings.graphic_adapter();
        if matches!(self.graphic, Held::Ready(_)) && self.graphic_for != stored {
            self.graphic = Held::Empty;
        }
        if self.graphic.may_try() {
            let adapters = graphic_targets(&sucrose_platform::current().gpu_adapters());
            match sucrose_sysinfo::resolve_adapter(&stored, &adapters) {
                Some((target, _)) => match GraphicSampler::new(&target.luid, &target.name, target.vendor_id) {
                    Ok(sampler) => {
                        self.graphic_for = stored;
                        self.graphic = Held::Ready(sampler);
                    }
                    Err(SysInfoError::Unsupported(what)) => {
                        tracing::debug!(group = ?DataGroup::Graphic, what, "the data group has no provider on this OS");
                        return None;
                    }
                    Err(error) => {
                        self.failed(DataGroup::Graphic, &error);
                        self.graphic = Held::Failed(Instant::now());
                    }
                },
                None => {
                    self.failed(
                        DataGroup::Graphic,
                        &SysInfoError::Os {
                            call: "gpu_adapters",
                            message: "no graphics adapter".to_owned(),
                        },
                    );
                    self.graphic = Held::Failed(Instant::now());
                }
            }
        }
        match &mut self.graphic {
            Held::Ready(sampler) => Some(sampler.sample()),
            _ => Some(sucrose_sysinfo::graphic_unavailable()),
        }
    }

    /// The Network group: the adapter list is read, the throughput counters of the selected adapter are opened and the ping
    /// starts at the first reading, and all of it is kept until the group is released. The adapter is the stored one when the
    /// machine lists it, else the first (the Network rule saves that choice, the group only follows it); a changed setting
    /// makes a new state. Where the sampler finds the adapter itself it gets the stored name and no list is read: it follows
    /// the default route while none is chosen. Nothing is sampled and no packet is sent while no page wants the group (D-24,
    /// T-04-138).
    fn network(&mut self) -> Option<Value> {
        let stored = self.settings.network();
        if matches!(&self.network, Held::Ready(state) if state.made_for != stored) {
            self.network = Held::Empty;
        }
        if self.network.may_try() {
            let resolved = if sucrose_sysinfo::SAMPLER_FINDS_ADAPTER {
                Ok(Some((stored.0.clone(), false)))
            } else {
                sucrose_sysinfo::adapters().map(|list| sucrose_sysinfo::resolve_network_adapter(&stored.0, &list))
            };
            match resolved {
                Ok(resolved) => {
                    let (adapter, found) = resolved.map_or_else(|| (stored.0.clone(), false), |(name, _)| (name, true));
                    let throughput = found
                        .then(|| ThroughputSampler::new(&adapter))
                        .and_then(|opened| opened.inspect_err(|error| self.failed(DataGroup::Network, error)).ok());
                    let pinger = Pinger::start(&stored.1)
                        .inspect_err(|error| tracing::debug!(%error, "no ping on this OS"))
                        .ok();
                    self.network = Held::Ready(NetworkState {
                        made_for: stored,
                        adapter,
                        found,
                        throughput,
                        pinger,
                    });
                }
                Err(SysInfoError::Unsupported(what)) => {
                    tracing::debug!(group = ?DataGroup::Network, what, "the data group has no provider on this OS");
                    return None;
                }
                Err(error) => {
                    self.failed(DataGroup::Network, &error);
                    self.network = Held::Failed(Instant::now());
                }
            }
        }
        let Held::Ready(state) = &mut self.network else {
            return Some(sucrose_sysinfo::network_unavailable());
        };
        let (upload, download) = state
            .throughput
            .as_mut()
            .and_then(|sampler| sampler.read().ok())
            .unwrap_or((0.0, 0.0));
        let ping = state.pinger.as_ref().and_then(Pinger::latest);
        // A sampler without an adapter has not found one yet.
        let measured = state.throughput.as_ref().map(ThroughputSampler::adapter);
        Some(sucrose_sysinfo::network_snapshot(&NetworkReading {
            adapter: measured.flatten().unwrap_or(&state.adapter).to_owned(),
            found: state.found && measured != Some(None),
            upload,
            download,
            online: ping.as_ref().is_some_and(|reading| reading.online),
            host: ping.as_ref().map(|reading| reading.host.clone()).unwrap_or_default(),
            ping: ping.and_then(|reading| reading.sent),
        }))
    }

    /// The Storage group: the disk counters are opened by the first reading and kept until the group is released; the
    /// sampler asks WMI for the drive list at most every 10 s. A failing source gives the legacy default and is tried again
    /// after [`RETRY_AFTER`]; a failed drive list keeps the drives the group had (D-24).
    fn storage(&mut self) -> Option<Value> {
        if self.storage.may_try() {
            match StorageSampler::new() {
                Ok(sampler) => self.storage = Held::Ready(sampler),
                Err(SysInfoError::Unsupported(what)) => {
                    tracing::debug!(group = ?DataGroup::Storage, what, "the data group has no provider on this OS");
                    return None;
                }
                Err(error) => {
                    self.failed(DataGroup::Storage, &error);
                    self.storage = Held::Failed(Instant::now());
                }
            }
        }
        let Held::Ready(sampler) = &mut self.storage else {
            return Some(sucrose_sysinfo::storage_unavailable());
        };
        let read = sampler.read();
        let drives_error = sampler.take_drives_error();
        if let Some(error) = drives_error {
            self.failed(DataGroup::Storage, &error);
        }
        match read {
            Ok(readings) => Some(sucrose_sysinfo::storage_snapshot(&readings)),
            Err(error) => {
                self.failed(DataGroup::Storage, &error);
                self.storage = Held::Failed(Instant::now());
                Some(sucrose_sysinfo::storage_unavailable())
            }
        }
    }

    /// The Audio group: the loopback capture is opened by the first reading and kept until the group is released (D-24). A
    /// device that cannot be captured gives the legacy default and is tried again after [`RETRY_AFTER`]. While the person
    /// refuses the capture or has not answered (D-10) there is none, and the page gets silence.
    fn audio(&mut self) -> Option<Value> {
        // Asked before anything of the capture: no tap is built while it is refused or the question is open.
        let step = self.gate.step();
        if let Some(state) = self.gate.news() {
            (self.tell)(state);
        }
        if step == GateStep::Silent {
            if matches!(self.audio, Held::Ready(_)) {
                tracing::info!("audio capture stopped, the sound is not allowed");
            }
            // Empty, not failed: an allowed capture starts at the next reading.
            self.audio = Held::Empty;
            // What is playing needs no permission, so the media session is followed without a capture too.
            let media = self.media_fields();
            return Some(sucrose_sysinfo::audio_silent_with(
                &media.unwrap_or_else(sucrose_sysinfo::media_unavailable),
            ));
        }
        if self.audio.may_try() {
            match (self.start_capture)() {
                Ok(capture) => {
                    tracing::info!(format = capture.format(), "audio capture started");
                    self.audio = Held::Ready(capture);
                }
                Err(SysInfoError::Unsupported(what)) => {
                    tracing::debug!(group = ?DataGroup::Audio, what, "the data group has no provider on this OS");
                    return None;
                }
                Err(error) => {
                    self.failed(DataGroup::Audio, &error);
                    self.audio = Held::Failed(Instant::now());
                }
            }
        }
        // After the capture: a system without one has no Audio group, and no media session is opened for it.
        let media = self.media_fields();
        Some(match (&self.audio, media) {
            (Held::Ready(capture), Some(media)) => capture.snapshot_with(&media),
            (Held::Ready(capture), None) => capture.snapshot(),
            (_, Some(media)) => sucrose_sysinfo::audio_unavailable_with(&media),
            (_, None) => sucrose_sysinfo::audio_unavailable(),
        })
    }

    /// The media keys of the Audio group: the media session is opened by the first reading and kept until the group is
    /// released. `None` when there is none (the group then keeps its legacy defaults for those keys): an OS or a Mac
    /// without a way to it, or a way that turned out to be closed, is not tried again before the release.
    fn media_fields(&mut self) -> Option<serde_json::Map<String, Value>> {
        if self.media.may_try() {
            match (self.start_media)() {
                Ok(session) => self.media = Held::Ready(session),
                Err(SysInfoError::Unsupported(what)) => {
                    tracing::debug!(group = ?DataGroup::Audio, what, "the media session is not available");
                    self.media = Held::Off;
                }
                Err(error) => {
                    self.failed(DataGroup::Audio, &error);
                    self.media = Held::Failed(Instant::now());
                }
            }
        }
        let Held::Ready(session) = &self.media else {
            return None;
        };
        let Some(reason) = session.closed() else {
            return Some(session.fields());
        };
        tracing::warn!(%reason, "the media session is not available");
        // What the closing cleared of the cover still reaches the page.
        self.last_cover = session.thumbnail_if_changed();
        self.media = Held::Off;
        None
    }

    /// The album art of the current track when the track changed since the last call (the Audio group's media session).
    fn take_thumbnail(&mut self) -> Option<String> {
        match &self.media {
            Held::Ready(session) => session.thumbnail_if_changed(),
            _ => self.last_cover.take(),
        }
    }

    /// No running page wants `group` any more: whatever is held for it goes (the counters close, a cached read is
    /// dropped, so a later page reads it afresh) and a failure may be logged again.
    fn release(&mut self, group: DataGroup) {
        match group {
            DataGroup::Processor => self.processor = Held::Empty,
            DataGroup::Graphic => self.graphic = Held::Empty,
            // The pinger ends with its state; the counters close.
            DataGroup::Network => self.network = Held::Empty,
            // The counters close and the cached drive list goes with the sampler.
            DataGroup::Storage => self.storage = Held::Empty,
            DataGroup::Audio => {
                if matches!(self.audio, Held::Ready(_)) {
                    tracing::info!("audio capture stopped");
                }
                // Dropping the capture stops its thread and lets the device go.
                self.audio = Held::Empty;
                // The media session goes with it: what is playing is followed only while a page wants Audio (T-04-64).
                if matches!(self.media, Held::Ready(_)) {
                    tracing::info!("media session released");
                }
                self.media = Held::Empty;
                self.last_cover = None;
                // The permission is read again before the next capture, and told again to who forgot it.
                self.gate.look_again();
            }
            DataGroup::Bios => self.bios = Held::Empty,
            DataGroup::Motherboard => self.motherboard = Held::Empty,
            _ => {}
        }
        self.logged.remove(&group);
    }
}

/// A sound permission for tests that never asks the person: granted where the OS asks nothing, refused on macOS, so that
/// a test run there builds no tap and raises no question.
#[cfg(test)]
fn silent_source() -> PermissionSource {
    PermissionSource::new(
        || {
            Some(if cfg!(target_os = "macos") {
                PermissionState::Denied
            } else {
                PermissionState::Granted
            })
        },
        |_| {},
    )
}

/// The sampler of this build and the release that goes with it: the groups `sucrose-sysinfo` provides, as the JSON text
/// the legacy payload holds. Everything the sampler holds sits behind one lock, so a release from the service thread
/// waits for a reading in progress on the hub thread.
#[cfg(test)]
#[must_use]
pub fn system_sampling() -> (Sampler, Release) {
    let (sample, release, _take, _look) =
        system_sampling_with_thumbnails(DataSettings::default(), silent_source(), Box::new(|_| {}));
    (sample, release)
}

/// [`system_sampling`] with the source of the album art of the Audio group, which shares the sampler's media session,
/// and the permission the Audio group's capture needs: `source` is where it is read and asked for, `tell` hears it, and
/// the last closure makes the next reading look at it again without the sampler's lock.
#[must_use]
pub fn system_sampling_with_thumbnails(
    settings: DataSettings,
    source: PermissionSource,
    tell: TellPermission,
) -> (Sampler, Release, TakeThumbnail, LookAgain) {
    sampling(SystemState::with_permission(settings, source, tell))
}

/// The closures over one [`SystemState`].
fn sampling(state: SystemState) -> (Sampler, Release, TakeThumbnail, LookAgain) {
    let look_again = state.gate.looker();
    let state = Arc::new(Mutex::new(state));
    let sample: Sampler = {
        let state = Arc::clone(&state);
        Arc::new(move |group| {
            let value = state.lock().unwrap_or_else(PoisonError::into_inner).read(group)?;
            serde_json::to_string(&value).ok()
        })
    };
    let take: TakeThumbnail = {
        let state = Arc::clone(&state);
        Arc::new(move || state.lock().unwrap_or_else(PoisonError::into_inner).take_thumbnail())
    };
    let release: Release = Arc::new(move |group| {
        state.lock().unwrap_or_else(PoisonError::into_inner).release(group);
    });
    (sample, release, take, look_again)
}

/// The sampler of [`system_sampling`] without its release.
#[cfg(test)]
#[must_use]
pub fn system_sampler() -> Sampler {
    system_sampling().0
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::permissions::fake::FakePermission;

    type Log = Arc<Mutex<Vec<(u8, Vec<DataGroup>)>>>;

    /// A sampler that counts the reads of each group and answers `{"g":"<Debug name>"}`.
    fn counting_sampler() -> (Sampler, Arc<Mutex<Vec<DataGroup>>>) {
        let reads = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&reads);
        let sample: Sampler = Arc::new(move |group| {
            kept.lock().expect("reads").push(group);
            Some(format!("{{\"g\":\"{group:?}\"}}"))
        });
        (sample, reads)
    }

    /// A deliverer that records what each slot was offered and answers with `answer(slot)`.
    fn recording_deliver(answer: impl Fn(u8) -> Delivery + Send + Sync + 'static) -> (Deliver, Log) {
        let log: Log = Arc::default();
        let kept = Arc::clone(&log);
        let deliver: Deliver = Arc::new(move |slot, batch| {
            kept.lock()
                .expect("log")
                .push((slot, batch.iter().map(|(group, _)| *group).collect()));
            answer(slot)
        });
        (deliver, log)
    }

    #[test]
    fn a_pass_reads_a_group_once_however_many_slots_want_it_and_each_slot_gets_its_own_groups() {
        let (sample, reads) = counting_sampler();
        let (deliver, log) = recording_deliver(|_| Delivery::Sent);
        let slots = vec![
            (0, vec![DataGroup::Date]),
            (1, vec![DataGroup::Date, DataGroup::Bios]),
            (2, vec![DataGroup::Bios]),
        ];

        pass(0, &slots, &sample, &deliver, None, &mut PassState::default());

        assert_eq!(
            *reads.lock().expect("reads"),
            [DataGroup::Bios, DataGroup::Date],
            "one collector per group, in payload order"
        );
        assert_eq!(
            *log.lock().expect("log"),
            [
                (0, vec![DataGroup::Date]),
                (1, vec![DataGroup::Bios, DataGroup::Date]),
                (2, vec![DataGroup::Bios])
            ]
        );
    }

    #[test]
    fn a_pass_reads_only_the_groups_somebody_wants() {
        let (sample, reads) = counting_sampler();
        let (deliver, _log) = recording_deliver(|_| Delivery::Sent);

        pass(
            0,
            &[(0, vec![DataGroup::Date])],
            &sample,
            &deliver,
            None,
            &mut PassState::default(),
        );
        pass(1, &[], &sample, &deliver, None, &mut PassState::default());

        assert_eq!(*reads.lock().expect("reads"), [DataGroup::Date]);
    }

    #[test]
    fn a_group_is_read_at_its_own_cadence() {
        let (sample, reads) = counting_sampler();
        let (deliver, log) = recording_deliver(|_| Delivery::Sent);
        let slots = vec![(0, vec![DataGroup::Date, DataGroup::Memory])];

        for tick in 0..11 {
            pass(tick, &slots, &sample, &deliver, None, &mut PassState::default());
        }

        let reads = reads.lock().expect("reads");
        assert_eq!(reads.iter().filter(|group| **group == DataGroup::Date).count(), 11);
        assert_eq!(
            reads.iter().filter(|group| **group == DataGroup::Memory).count(),
            2,
            "ticks 0 and 10"
        );
        assert_eq!(log.lock().expect("log").len(), 11);
    }

    #[test]
    fn a_full_queue_drops_the_snapshot_and_the_next_tick_sends_a_fresh_one() {
        let (sample, reads) = counting_sampler();
        let full = Arc::new(AtomicUsize::new(1));
        let counter = Arc::clone(&full);
        let (deliver, log) = recording_deliver(move |_| {
            if counter.fetch_sub(1, Ordering::SeqCst) > 0 {
                Delivery::Dropped
            } else {
                Delivery::Sent
            }
        });
        let slots = vec![(0, vec![DataGroup::Date])];

        pass(0, &slots, &sample, &deliver, None, &mut PassState::default());
        pass(1, &slots, &sample, &deliver, None, &mut PassState::default());

        assert_eq!(
            reads.lock().expect("reads").len(),
            2,
            "the hub read again, it did not wait"
        );
        assert_eq!(log.lock().expect("log").len(), 2);
    }

    #[test]
    fn a_group_without_a_provider_sends_nothing() {
        let sample: Sampler = Arc::new(|_| None);
        let (deliver, log) = recording_deliver(|_| Delivery::Sent);

        pass(
            0,
            &[(0, vec![DataGroup::Audio])],
            &sample,
            &deliver,
            None,
            &mut PassState::default(),
        );

        assert!(log.lock().expect("log").is_empty());
    }

    /// A blob deliverer that records "blob <slot> <id> <size>" lines into `log`, and a data deliverer that records "data <slot>".
    fn blob_log(
        log: &Arc<Mutex<Vec<String>>>,
        answer: impl Fn(u8) -> Delivery + Send + Sync + 'static,
    ) -> (Deliver, DeliverBlob) {
        let for_data = Arc::clone(log);
        let deliver: Deliver = Arc::new(move |slot, _batch| {
            for_data.lock().expect("log").push(format!("data {slot}"));
            Delivery::Sent
        });
        let for_blob = Arc::clone(log);
        let blob: DeliverBlob = Arc::new(move |slot, id, bytes| {
            for_blob
                .lock()
                .expect("log")
                .push(format!("blob {slot} {id} {}", bytes.len()));
            answer(slot)
        });
        (deliver, blob)
    }

    /// A source that gives each text once, in order, then nothing.
    fn art_source(texts: &[&str]) -> TakeThumbnail {
        let queue = Arc::new(Mutex::new(
            texts.iter().map(|text| (*text).to_owned()).collect::<Vec<_>>(),
        ));
        Arc::new(move || {
            let mut queue = queue.lock().expect("queue");
            if queue.is_empty() { None } else { Some(queue.remove(0)) }
        })
    }

    #[test]
    fn a_changed_thumbnail_goes_to_each_audio_renderer_once_before_the_data_batch() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (deliver, blob) = blob_log(&log, |_| Delivery::Sent);
        let thumbnails = Thumbnails {
            take: art_source(&["QUJD"]),
            deliver: blob,
        };
        let (sample, _reads) = counting_sampler();
        let slots = vec![(0, vec![DataGroup::Audio]), (1, vec![DataGroup::Date])];
        let mut state = PassState::default();

        pass(0, &slots, &sample, &deliver, Some(&thumbnails), &mut state);
        pass(1, &slots, &sample, &deliver, Some(&thumbnails), &mut state);

        assert_eq!(
            *log.lock().expect("log"),
            ["blob 0 1 4", "data 0", "data 1", "data 0", "data 1"],
            "the art goes out once, only to the Audio renderer, and before its data"
        );
    }

    #[test]
    fn a_renderer_that_wants_audio_later_gets_the_art_it_missed() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (deliver, blob) = blob_log(&log, |_| Delivery::Sent);
        let thumbnails = Thumbnails {
            take: art_source(&["QUJD"]),
            deliver: blob,
        };
        let (sample, _reads) = counting_sampler();
        let mut state = PassState::default();

        pass(
            0,
            &[(0, vec![DataGroup::Audio])],
            &sample,
            &deliver,
            Some(&thumbnails),
            &mut state,
        );
        pass(
            1,
            &[(0, vec![DataGroup::Audio]), (1, vec![DataGroup::Audio])],
            &sample,
            &deliver,
            Some(&thumbnails),
            &mut state,
        );

        let log = log.lock().expect("log");
        assert_eq!(log.iter().filter(|line| line.starts_with("blob 0 ")).count(), 1);
        assert_eq!(log.iter().filter(|line| line.starts_with("blob 1 1 ")).count(), 1);
    }

    #[test]
    fn a_new_track_goes_out_under_a_new_id_and_an_empty_art_is_a_blob_of_no_bytes() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (deliver, blob) = blob_log(&log, |_| Delivery::Sent);
        let thumbnails = Thumbnails {
            take: art_source(&["QUJD", ""]),
            deliver: blob,
        };
        let (sample, _reads) = counting_sampler();
        let slots = vec![(0, vec![DataGroup::Audio])];
        let mut state = PassState::default();

        for tick in 0..3 {
            pass(tick, &slots, &sample, &deliver, Some(&thumbnails), &mut state);
        }

        let blobs: Vec<String> = log
            .lock()
            .expect("log")
            .iter()
            .filter(|line| line.starts_with("blob"))
            .cloned()
            .collect();
        assert_eq!(blobs, ["blob 0 1 4", "blob 0 2 0"]);
    }

    #[test]
    fn a_full_queue_offers_the_art_again_as_a_new_blob_on_the_next_tick() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let refusals = Arc::new(AtomicUsize::new(1));
        let counter = Arc::clone(&refusals);
        let (deliver, blob) = blob_log(&log, move |_| {
            if counter.fetch_sub(1, Ordering::SeqCst) > 0 {
                Delivery::Dropped
            } else {
                Delivery::Sent
            }
        });
        let thumbnails = Thumbnails {
            take: art_source(&["QUJD"]),
            deliver: blob,
        };
        let (sample, _reads) = counting_sampler();
        let slots = vec![(0, vec![DataGroup::Audio])];
        let mut state = PassState::default();

        pass(0, &slots, &sample, &deliver, Some(&thumbnails), &mut state);
        pass(1, &slots, &sample, &deliver, Some(&thumbnails), &mut state);
        pass(2, &slots, &sample, &deliver, Some(&thumbnails), &mut state);

        let blobs: Vec<String> = log
            .lock()
            .expect("log")
            .iter()
            .filter(|line| line.starts_with("blob"))
            .cloned()
            .collect();
        assert_eq!(
            blobs,
            ["blob 0 1 4", "blob 0 2 4"],
            "a retry is a blob of its own, then it stays served"
        );
    }

    #[test]
    fn nothing_is_held_or_delivered_while_no_page_wants_audio() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (deliver, blob) = blob_log(&log, |_| Delivery::Sent);
        let thumbnails = Thumbnails {
            take: art_source(&["QUJD"]),
            deliver: blob,
        };
        let (sample, _reads) = counting_sampler();
        let mut state = PassState::default();

        pass(
            0,
            &[(0, vec![DataGroup::Date])],
            &sample,
            &deliver,
            Some(&thumbnails),
            &mut state,
        );

        assert!(state.thumbnail.current.is_none());
        assert!(log.lock().expect("log").iter().all(|line| !line.starts_with("blob")));
    }

    #[test]
    fn art_at_the_media_session_limit_goes_out_as_one_whole_blob() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (deliver, blob) = blob_log(&log, |_| Delivery::Sent);
        let full = "A".repeat(sucrose_sysinfo::THUMBNAIL_TEXT_MAX);
        let take: TakeThumbnail = {
            let once = Arc::new(Mutex::new(Some(full)));
            Arc::new(move || once.lock().expect("once").take())
        };
        let thumbnails = Thumbnails { take, deliver: blob };
        let (sample, _reads) = counting_sampler();

        pass(
            0,
            &[(0, vec![DataGroup::Audio])],
            &sample,
            &deliver,
            Some(&thumbnails),
            &mut PassState::default(),
        );

        assert_eq!(
            log.lock().expect("log")[0],
            format!("blob 0 1 {}", sucrose_sysinfo::THUMBNAIL_TEXT_MAX)
        );
    }

    #[test]
    fn art_over_the_blob_cap_is_replaced_by_an_empty_one() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (deliver, blob) = blob_log(&log, |_| Delivery::Sent);
        let huge = "A".repeat(BLOB_MAX + 1);
        let take: TakeThumbnail = {
            let once = Arc::new(Mutex::new(Some(huge)));
            Arc::new(move || once.lock().expect("once").take())
        };
        let thumbnails = Thumbnails { take, deliver: blob };
        let (sample, _reads) = counting_sampler();

        pass(
            0,
            &[(0, vec![DataGroup::Audio])],
            &sample,
            &deliver,
            Some(&thumbnails),
            &mut PassState::default(),
        );

        assert_eq!(log.lock().expect("log")[0], "blob 0 1 0");
    }

    #[test]
    fn the_system_sampler_gives_the_date_and_leaves_out_what_this_os_cannot_read() {
        let sample = system_sampler();

        #[cfg(not(any(windows, target_os = "macos")))]
        assert!(sample(DataGroup::Storage).is_none(), "no disk counters on this OS");
        #[cfg(any(windows, target_os = "macos"))]
        {
            let text = sample(DataGroup::Date).expect("the date reads");
            let value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
            assert_eq!(value["State"], true);
            assert!(!text.contains('\n'), "compact, as the legacy payload");
        }
        // Only the State is compared: the storage group holds the volumes' serial numbers, which no message may print.
        #[cfg(target_os = "macos")]
        for group in [DataGroup::Memory, DataGroup::Processor, DataGroup::Storage] {
            let text = sample(group).unwrap_or_else(|| panic!("the group {group:?} reads"));
            let value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
            assert_eq!(value["State"], true, "{group:?}");
        }
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn the_network_group_has_the_legacy_keys_and_its_counters_and_pinger_go_with_the_group() {
        let mut state = SystemState::new();
        let value = state.read(DataGroup::Network).expect("the network group reads");
        let keys: Vec<&str> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "Host",
                "Name",
                "Ping",
                "State",
                "Total",
                "Online",
                "Upload",
                "Download",
                "PingData",
                "TotalData",
                "UploadData",
                "PingAddress",
                "DownloadData",
                "FormatTotalData",
                "FormatUploadData",
                "FormatDownloadData"
            ]
        );
        assert!(
            matches!(state.network, Held::Ready(_)),
            "the counters and the pinger are held"
        );

        // Another stored adapter or host makes a new state, and a release drops it.
        state.settings.set_network("No such adapter", "Google");
        let other = state.read(DataGroup::Network).expect("the network group reads");
        assert!(
            matches!(&state.network, Held::Ready(held) if held.made_for == ("No such adapter".to_owned(), "Google".to_owned())),
            "a changed setting makes a new state"
        );
        // An adapter the machine does not list is replaced by the first one it lists, as the Network rule does.
        assert_eq!(other["State"], true);
        assert_ne!(other["Name"], "No such adapter");
        state.release(DataGroup::Network);
        assert!(
            matches!(state.network, Held::Empty),
            "nothing is held once no page wants the group"
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_storage_group_has_the_legacy_keys_and_its_counters_go_with_the_group() {
        let mut state = SystemState::new();
        let first = state.read(DataGroup::Storage).expect("the storage group reads");
        let keys: Vec<&str> = first
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["State", "Drivers", "LogicalDrivers", "PhysicalDrivers"]);
        assert!(matches!(state.storage, Held::Ready(_)), "the counters are held");

        thread::sleep(Duration::from_millis(1100));
        let second = state.read(DataGroup::Storage).expect("the storage group reads");
        assert_eq!(second["State"], true, "this machine has a logical drive");
        assert!(
            second["LogicalDrivers"]
                .as_array()
                .is_some_and(|disks| disks.iter().any(|disk| disk["Name"] == "_Total")),
            "the disk rates are read: {second}"
        );

        state.release(DataGroup::Storage);
        assert!(
            matches!(state.storage, Held::Empty),
            "nothing is held once no page wants the group"
        );
    }

    fn module() -> (DataModule, Arc<Mutex<Vec<DataGroup>>>, Log) {
        let (sample, reads) = counting_sampler();
        let (deliver, log) = recording_deliver(|_| Delivery::Sent);
        (DataModule::new(sample, deliver), reads, log)
    }

    #[test]
    fn the_hub_does_not_exist_until_a_renderer_wants_data() {
        let (module, reads, _log) = module();

        assert!(!module.running());
        thread::sleep(TICK * 3);
        assert!(
            reads.lock().expect("reads").is_empty(),
            "nothing is sampled while nobody wants data"
        );
    }

    #[test]
    fn an_empty_wish_starts_nothing() {
        let (mut module, _reads, _log) = module();

        module.want(0, 10, &[]);

        assert!(!module.running());
    }

    #[test]
    fn the_hub_runs_while_a_renderer_wants_data_and_stops_with_the_last_one() {
        let (mut module, reads, log) = module();

        module.want(0, 10, &[DataGroup::Date, DataGroup::Date]);
        module.want(1, 11, &[DataGroup::Date]);
        assert!(module.running());
        thread::sleep(TICK * 4);

        module.release(0, Some(10));
        assert!(module.running(), "the second renderer still wants data");
        module.release(1, None);
        assert!(!module.running());
        let after_stop = reads.lock().expect("reads").len();
        assert!(after_stop >= 2, "the hub ticked while it ran: {after_stop}");
        thread::sleep(TICK * 3);
        assert_eq!(
            reads.lock().expect("reads").len(),
            after_stop,
            "no sampling after the last renderer ended"
        );
        let log = log.lock().expect("log");
        assert!(log.iter().any(|(slot, _)| *slot == 0) && log.iter().any(|(slot, _)| *slot == 1));
    }

    #[test]
    fn the_exit_of_a_replaced_renderer_leaves_its_replacement_wanted() {
        let (mut module, _reads, _log) = module();
        module.want(0, 20, &[DataGroup::Date]);

        module.release(0, Some(10));

        assert!(module.running(), "pid 10 is not the renderer that asked");
        module.release(0, Some(20));
        assert!(!module.running());
    }

    #[test]
    fn a_later_wish_of_a_slot_replaces_the_earlier_one() {
        let (mut module, _reads, _log) = module();

        module.want(0, 10, &[DataGroup::Date]);
        module.want(0, 11, &[DataGroup::Memory]);

        assert_eq!(lock(&module.wanted).get(&0).map(|entry| entry.pid), Some(11));
        assert_eq!(
            lock(&module.wanted).get(&0).map(|entry| entry.groups.clone()),
            Some(vec![DataGroup::Memory])
        );
    }

    #[test]
    fn the_date_is_asked_for_every_tick() {
        assert_eq!(every_ticks(DataGroup::Date), 1);
    }

    #[test]
    fn memory_processor_bios_and_motherboard_are_asked_for_once_a_second() {
        for group in [
            DataGroup::Memory,
            DataGroup::Processor,
            DataGroup::Bios,
            DataGroup::Motherboard,
        ] {
            assert_eq!(every_ticks(group), 10, "{group:?}");
        }
    }

    /// A release that records the groups it was called for.
    fn recording_release() -> (Release, Arc<Mutex<Vec<DataGroup>>>) {
        let released = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&released);
        let release: Release = Arc::new(move |group| kept.lock().expect("released").push(group));
        (release, released)
    }

    #[test]
    fn a_group_is_released_when_its_last_renderer_stops_wanting_it_while_the_hub_goes_on() {
        let (sample, _reads) = counting_sampler();
        let (deliver, _log) = recording_deliver(|_| Delivery::Sent);
        let (release, released) = recording_release();
        let mut module = DataModule::new(sample, deliver).with_release(release);

        module.want(0, 10, &[DataGroup::Date, DataGroup::Processor]);
        module.want(1, 11, &[DataGroup::Processor]);
        module.want(0, 10, &[DataGroup::Date]);
        assert!(
            released.lock().expect("released").is_empty(),
            "renderer 1 still wants the processor"
        );
        module.release(1, None);

        assert!(module.running(), "renderer 0 still wants the date");
        assert_eq!(*released.lock().expect("released"), [DataGroup::Processor]);
    }

    #[test]
    fn every_group_is_released_when_the_hub_stops() {
        let (sample, _reads) = counting_sampler();
        let (deliver, _log) = recording_deliver(|_| Delivery::Sent);
        let (release, released) = recording_release();
        let mut module = DataModule::new(sample, deliver).with_release(release);
        module.want(0, 10, &[DataGroup::Memory]);

        module.release(0, None);

        assert!(!module.running());
        let released = released.lock().expect("released");
        assert!(
            DataGroup::ALL.iter().all(|group| released.contains(group)),
            "{released:?}"
        );
    }

    /// Collects the warnings logged on the thread that runs [`warnings_during`], one `name=value` line each.
    #[derive(Default)]
    struct WarningCollector(Arc<Mutex<Vec<String>>>, bool /* debug lines too */);

    impl tracing::Subscriber for WarningCollector {
        fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
            let most = if self.1 {
                tracing::Level::DEBUG
            } else {
                tracing::Level::WARN
            };
            *metadata.level() <= most
        }

        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }

        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

        fn event(&self, event: &tracing::Event<'_>) {
            use std::fmt::Write as _;
            let mut line = format!("{} ", event.metadata().level());
            event.record(&mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                let _ = write!(line, "{}={value:?} ", field.name());
            });
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(line.trim_end().to_owned());
        }

        fn enter(&self, _: &tracing::span::Id) {}

        fn exit(&self, _: &tracing::span::Id) {}
    }

    /// Runs `run` and returns its value with the warnings it logged on this thread. A data group that cannot be read
    /// only logs why (the page gets the legacy default) and a unit test has no subscriber, so an assertion on such a
    /// group can name the error only through this.
    fn warnings_during<T>(run: impl FnOnce() -> T) -> (T, Vec<String>) {
        let collector = WarningCollector::default();
        let lines = Arc::clone(&collector.0);
        let value = crate::test_log::with_subscriber(collector, run);
        let lines = lines.lock().unwrap_or_else(PoisonError::into_inner).clone();
        (value, lines)
    }

    #[cfg(windows)]
    #[test]
    fn the_system_sampler_reads_bios_and_motherboard_once_and_keeps_them_until_released() {
        let (sample, release) = system_sampling();

        for group in [DataGroup::Bios, DataGroup::Motherboard] {
            let (first, warnings) = warnings_during(|| sample(group));
            let first: serde_json::Value = serde_json::from_str(&first.expect("WMI group reads")).expect("JSON");
            assert_eq!(
                first["State"], true,
                "{group:?} could not be read from WMI; the warnings it logged: {warnings:?}"
            );
            let again: serde_json::Value =
                serde_json::from_str(&sample(group).expect("kept group reads")).expect("JSON");
            assert_eq!(first, again, "{group:?} is read once and kept");
            release(group);
            assert!(sample(group).is_some(), "{group:?} is read afresh after the release");
        }
    }

    #[test]
    fn a_failed_one_time_read_gives_the_legacy_default_and_is_not_retried_at_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static ATTEMPTS: AtomicUsize = AtomicUsize::new(0);
        fn failing() -> Result<serde_json::Value, SysInfoError> {
            ATTEMPTS.fetch_add(1, Ordering::SeqCst);
            Err(SysInfoError::Os {
                call: "WMI query",
                message: "no WMI".to_owned(),
            })
        }
        let mut state = SystemState::new();
        let mut held = Held::Empty;

        let first = state.once(DataGroup::Bios, &mut held, failing, sucrose_sysinfo::bios_unavailable);
        let second = state.once(DataGroup::Bios, &mut held, failing, sucrose_sysinfo::bios_unavailable);

        assert_eq!(
            first.as_ref().map(|value| &value["State"]),
            Some(&serde_json::json!(false))
        );
        assert_eq!(first, second);
        assert_eq!(
            ATTEMPTS.load(Ordering::SeqCst),
            1,
            "the failure is kept for the retry delay"
        );
        assert!(state.logged.contains(&DataGroup::Bios), "the failure was logged once");
    }

    #[test]
    fn the_warning_of_a_failed_read_names_its_group_and_error_for_a_test() {
        fn failing() -> Result<serde_json::Value, SysInfoError> {
            Err(SysInfoError::Os {
                call: "WMI query",
                message: "HRESULT Call failed with: 0x80041003".to_owned(),
            })
        }
        let mut state = SystemState::new();
        let mut held = Held::Empty;

        let (value, warnings) =
            warnings_during(|| state.once(DataGroup::Bios, &mut held, failing, sucrose_sysinfo::bios_unavailable));

        assert_eq!(
            value.as_ref().map(|value| &value["State"]),
            Some(&serde_json::json!(false))
        );
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].contains("group=Bios")
                && warnings[0].contains("WMI query failed: HRESULT Call failed with: 0x80041003"),
            "{warnings:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_system_sampler_reads_the_battery_group_with_the_22_legacy_keys_in_order() {
        let (sample, _release) = system_sampling();

        let text = sample(DataGroup::Battery).expect("the battery group reads");
        let battery: serde_json::Value = serde_json::from_str(&text).expect("JSON");

        let keys: Vec<&str> = battery
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys.len(), 22);
        assert_eq!(keys[0], "Name");
        assert_eq!(keys[1], "State");
        assert_eq!(keys[21], "EstimatedChargeRemaining");
        assert!(battery["State"].is_boolean() && battery["LifePercent"].is_number());
        assert!(!text.contains('\n'), "compact, as the legacy payload");
        assert_eq!(every_ticks(DataGroup::Battery), 20, "every two seconds");
    }

    #[cfg(windows)]
    #[test]
    fn the_system_sampler_reads_memory_and_processor_and_releases_the_counters() {
        let (sample, release) = system_sampling();

        let memory: serde_json::Value =
            serde_json::from_str(&sample(DataGroup::Memory).expect("memory reads")).expect("JSON");
        assert_eq!(memory["State"], true);
        assert!(memory["MemoryLoad"].as_f64().is_some());
        let first: serde_json::Value =
            serde_json::from_str(&sample(DataGroup::Processor).expect("processor reads")).expect("JSON");
        assert!(first["Cores"].is_array());
        thread::sleep(Duration::from_millis(1100));
        let second: serde_json::Value =
            serde_json::from_str(&sample(DataGroup::Processor).expect("processor reads")).expect("JSON");
        assert_eq!(
            second["Type"], "Timer100NsInverse",
            "the second reading has real figures"
        );

        release(DataGroup::Processor);
        let again = sample(DataGroup::Processor).expect("a later page opens the counters afresh");
        assert!(again.contains("\"Cores\""));
    }

    #[cfg(windows)]
    #[test]
    fn the_graphic_group_opens_the_counters_on_the_first_reading_and_lets_them_go_on_release() {
        let settings = DataSettings::default();
        let mut state = SystemState::with_settings(settings.clone());
        assert!(
            matches!(state.graphic, Held::Empty),
            "nothing is held before a page wants the group"
        );

        // The adapter the hub measures on this machine, chosen by the hub's own rule. A machine with only Microsoft's
        // software renderer (a GPU-less CI runner) has none: the group then reports the legacy default and opens no
        // counters (D-002), so that is what the test expects there.
        let measured = sucrose_sysinfo::resolve_adapter(
            &settings.graphic_adapter(),
            &graphic_targets(&sucrose_platform::current().gpu_adapters()),
        );

        let first = state.read(DataGroup::Graphic).expect("the group reads");

        let keys: Vec<&str> = first
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["Max", "Min", "Now", "Name", "State", "Manufacturer"]);
        if measured.is_none() {
            assert!(
                matches!(state.graphic, Held::Failed(_)),
                "no adapter to measure: the group failed"
            );
            assert_eq!(first, sucrose_sysinfo::graphic_unavailable());

            // A failed source is left alone until RETRY_AFTER, also when the stored name changes.
            settings.set_graphic_adapter("No Such Adapter");
            let second = state.read(DataGroup::Graphic).expect("the group reads");
            assert_eq!(second, sucrose_sysinfo::graphic_unavailable());
            assert!(matches!(state.graphic, Held::Failed(_)));
            assert!(state.graphic_for.is_empty(), "no sampler was made");

            state.release(DataGroup::Graphic);
            assert!(matches!(state.graphic, Held::Empty));
            return;
        }
        assert!(matches!(state.graphic, Held::Ready(_)));
        thread::sleep(Duration::from_millis(300));
        let second = state.read(DataGroup::Graphic).expect("the group reads");
        assert_eq!(second["State"], true, "the second reading has real figures");
        assert!(second["Name"].as_str().is_some_and(|name| !name.is_empty()));

        // A stored name the machine does not have still measures the first hardware adapter, with a new sampler.
        settings.set_graphic_adapter("No Such Adapter");
        let _ = state.read(DataGroup::Graphic);
        assert_eq!(state.graphic_for, "No Such Adapter");

        state.release(DataGroup::Graphic);
        assert!(matches!(state.graphic, Held::Empty));
    }

    #[test]
    fn audio_is_released_when_its_last_page_stops_wanting_it_and_the_other_groups_go_on() {
        let (sample, _reads) = counting_sampler();
        let (deliver, _log) = recording_deliver(|_| Delivery::Sent);
        let (release, released) = recording_release();
        let mut module = DataModule::new(sample, deliver).with_release(release);

        module.want(0, 10, &[DataGroup::Date, DataGroup::Audio]);
        module.want(1, 11, &[DataGroup::Audio]);
        module.want(0, 10, &[DataGroup::Date]);
        assert!(
            released.lock().expect("released").is_empty(),
            "page 1 still wants the audio"
        );
        module.release(1, None);

        assert!(module.running(), "page 0 still wants the date");
        assert_eq!(*released.lock().expect("released"), [DataGroup::Audio]);
    }

    #[test]
    fn a_page_that_wants_audio_again_gets_it_read_afresh_after_the_release() {
        let (sample, reads) = counting_sampler();
        let (deliver, _log) = recording_deliver(|_| Delivery::Sent);
        let (release, released) = recording_release();
        let mut module = DataModule::new(sample, deliver).with_release(release);

        module.want(0, 10, &[DataGroup::Audio]);
        module.release(0, None);
        assert!(
            !module.running(),
            "no page wants anything: the hub and the capture are gone"
        );
        assert!(released.lock().expect("released").contains(&DataGroup::Audio));
        module.want(0, 12, &[DataGroup::Audio]);

        assert!(module.running());
        thread::sleep(TICK * 3);
        assert!(
            reads.lock().expect("reads").contains(&DataGroup::Audio),
            "the new page's hub reads the audio group"
        );
    }

    #[test]
    fn releasing_audio_forgets_a_failed_start_so_the_next_page_tries_at_once() {
        let mut state = SystemState::new();
        state.audio = Held::Failed(Instant::now());
        assert!(!state.audio.may_try(), "a failure waits for the retry delay");

        state.release(DataGroup::Audio);

        assert!(state.audio.may_try());
    }

    #[cfg(windows)]
    #[test]
    fn the_system_sampler_gives_the_audio_group_and_lets_the_capture_go_on_release() {
        let (sample, release) = system_sampling();

        let first: serde_json::Value =
            serde_json::from_str(&sample(DataGroup::Audio).expect("the audio group reads")).expect("JSON");
        thread::sleep(Duration::from_millis(300));
        let second: serde_json::Value =
            serde_json::from_str(&sample(DataGroup::Audio).expect("the audio group reads")).expect("JSON");

        for value in [&first, &second] {
            // A machine with a render device gives 128 bands; one without gives the legacy default.
            let bands = value["Data"].as_array().map(Vec::len);
            assert!(bands == Some(128) || bands == Some(0), "{bands:?}");
            assert_eq!(value["DataLeft"].as_array().map(Vec::len), bands);
            assert_eq!(value["DataRight"].as_array().map(Vec::len), bands);
        }
        release(DataGroup::Audio);
        assert!(
            sample(DataGroup::Audio).is_some(),
            "a later page opens the capture afresh"
        );
        release(DataGroup::Audio);
    }

    /// A sampler state whose sound permission is `fake` and whose capture only counts its starts; also the states told.
    #[allow(clippy::type_complexity)]
    fn audio_state(
        fake: &Arc<FakePermission>,
    ) -> (SystemState, Arc<AtomicUsize>, Arc<Mutex<Vec<Option<PermissionState>>>>) {
        let told = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&told);
        let mut state = SystemState::with_permission(
            DataSettings::default(),
            fake.source(),
            Box::new(move |permission| heard.lock().expect("told").push(permission)),
        );
        let starts = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&starts);
        state.start_capture = Box::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            Err(SysInfoError::Os {
                call: "test capture",
                message: "counted".to_owned(),
            })
        });
        (state, starts, told)
    }

    #[test]
    fn a_refusal_gives_silence_and_leaves_the_media_fields() {
        let fake = FakePermission::new(Some(PermissionState::Denied));
        let (mut state, starts, told) = audio_state(&fake);
        let media = |state: &SystemState| match &state.media {
            Held::Ready(session) => session.fields(),
            _ => sucrose_sysinfo::media_unavailable(),
        };

        state.read(DataGroup::Audio).expect("the group reads");
        assert!(!matches!(state.media, Held::Empty), "the media session was asked for");
        let before = media(&state);
        let audio = state.read(DataGroup::Audio).expect("the group reads");
        let after = media(&state);

        for bands in ["Data", "DataLeft", "DataRight"] {
            assert_eq!(audio[bands], serde_json::json!(vec![0.0_f32; 128]), "{bands}");
        }
        // Only the names are printed: the values are what plays on the machine that runs the test.
        for (key, value) in &before {
            if key != "State" && key != "ThumbnailString" {
                assert!(
                    audio[key] == *value || audio[key] == after[key],
                    "{key} is not what the media session gives"
                );
            }
        }
        assert_eq!(starts.load(Ordering::SeqCst), 0, "a refused capture is never started");
        assert_eq!(*told.lock().expect("told"), [Some(PermissionState::Denied)]);
    }

    #[test]
    fn an_allowed_question_starts_the_capture_at_the_next_reading() {
        let fake = FakePermission::new(Some(PermissionState::NotAsked));
        let (mut state, starts, told) = audio_state(&fake);

        state.read(DataGroup::Audio).expect("the group reads");
        state.read(DataGroup::Audio).expect("the group reads");
        assert_eq!(starts.load(Ordering::SeqCst), 0, "not while the question is open");

        fake.answer(true);
        state.read(DataGroup::Audio).expect("the group reads");
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        assert_eq!(
            *told.lock().expect("told"),
            [Some(PermissionState::NotAsked), Some(PermissionState::Granted)]
        );

        // A release of the group makes the next reading look again, and what it finds is told again.
        state.release(DataGroup::Audio);
        state.read(DataGroup::Audio).expect("the group reads");
        assert_eq!(fake.reads(), 2);
        assert_eq!(told.lock().expect("told").len(), 3);
        assert_eq!(fake.requests(), 1);
    }

    #[test]
    fn a_system_without_a_capture_opens_no_media_session() {
        let fake = FakePermission::new(Some(PermissionState::Granted));
        let (mut state, _starts, _told) = audio_state(&fake);
        state.start_capture = Box::new(|| Err(SysInfoError::Unsupported("test capture")));

        assert!(state.read(DataGroup::Audio).is_none(), "the group is not offered");
        assert!(
            matches!(state.media, Held::Empty),
            "a session was opened for a group that sends nothing"
        );
    }

    /// A media session of a test, closed from the third time the hub asks whether it is; the closing leaves an empty
    /// cover to be handed over.
    struct FakeMedia {
        asked: AtomicUsize,
        cover: Mutex<Option<String>>,
    }

    const CLOSED_REASON: &str = "the test command ended with exit status: 4";

    impl Media for FakeMedia {
        fn fields(&self) -> serde_json::Map<String, Value> {
            let mut fields = sucrose_sysinfo::media_unavailable();
            fields["State"] = serde_json::json!(true);
            fields
        }

        fn thumbnail_if_changed(&self) -> Option<String> {
            self.cover.lock().expect("cover").take()
        }

        fn closed(&self) -> Option<String> {
            if self.asked.fetch_add(1, Ordering::SeqCst) < 2 {
                return None;
            }
            *self.cover.lock().expect("cover") = Some(String::new());
            Some(CLOSED_REASON.to_owned())
        }
    }

    /// A sampler state whose media way is closed, as an OS without one (`unsupported`) or as a session that says so
    /// later; also the number of starts. The sound is `permission`.
    fn closed_media_state(unsupported: bool, permission: PermissionState) -> (SystemState, Arc<AtomicUsize>) {
        let (mut state, _captures, _told) = audio_state(&FakePermission::new(Some(permission)));
        let starts = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&starts);
        state.start_media = Box::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            if unsupported {
                return Err(SysInfoError::Unsupported("the media session"));
            }
            Ok(Box::new(FakeMedia {
                asked: AtomicUsize::new(0),
                cover: Mutex::new(None),
            }))
        });
        (state, starts)
    }

    #[test]
    fn a_closed_media_way_is_not_tried_again_until_a_page_asks_anew() {
        for unsupported in [true, false] {
            let (mut state, starts) = closed_media_state(unsupported, PermissionState::Denied);
            let collector = WarningCollector(Arc::default(), true);
            let lines = Arc::clone(&collector.0);

            crate::test_log::with_subscriber(collector, || {
                for _ in 0..200 {
                    state.read(DataGroup::Audio).expect("the group reads");
                }
            });

            assert_eq!(starts.load(Ordering::SeqCst), 1, "unsupported={unsupported}");
            let lines = lines.lock().unwrap_or_else(PoisonError::into_inner);
            let said: Vec<&String> = lines
                .iter()
                .filter(|line| line.contains("the media session is not available"))
                .collect();
            assert_eq!(said.len(), 1, "one line, unsupported={unsupported}: {lines:?}");
            // A way that is closed is a warning; an OS without one is not.
            let level = if unsupported { "DEBUG " } else { "WARN " };
            assert!(said[0].starts_with(level), "{said:?}");
            assert_eq!(said[0].contains(CLOSED_REASON), !unsupported, "{said:?}");
            // The cover a closing session left is handed over once.
            let left = (!unsupported).then(String::new);
            assert_eq!(state.take_thumbnail(), left);
            assert_eq!(state.take_thumbnail(), None);

            state.release(DataGroup::Audio);
            state.read(DataGroup::Audio).expect("the group reads");
            assert_eq!(starts.load(Ordering::SeqCst), 2, "a new wish tries anew");
        }
    }

    #[test]
    fn the_spectrum_flows_while_the_media_way_is_closed() {
        let nothing = sucrose_sysinfo::media_unavailable();
        for unsupported in [true, false] {
            let (mut state, _starts) = closed_media_state(unsupported, PermissionState::Denied);
            // A session that closes later says what plays before: read past that.
            for _ in 0..3 {
                state.read(DataGroup::Audio).expect("the group reads");
            }
            for _ in 0..5 {
                let audio = state.read(DataGroup::Audio).expect("the group reads");
                for bands in ["Data", "DataLeft", "DataRight"] {
                    assert_eq!(audio[bands].as_array().map(Vec::len), Some(128), "{bands}");
                }
                for (key, value) in &nothing {
                    assert_eq!(&audio[key], value, "{key}, unsupported={unsupported}");
                }
            }

            // With the sound allowed the capture is tried as ever (this one only counts).
            let (mut state, _starts) = closed_media_state(unsupported, PermissionState::Granted);
            let captures = Arc::new(AtomicUsize::new(0));
            let counted = Arc::clone(&captures);
            state.start_capture = Box::new(move || {
                counted.fetch_add(1, Ordering::SeqCst);
                Err(SysInfoError::Os {
                    call: "test capture",
                    message: "counted".to_owned(),
                })
            });
            for _ in 0..3 {
                state.read(DataGroup::Audio).expect("the group is offered");
            }
            let audio = state.read(DataGroup::Audio).expect("the group is offered");
            assert_eq!(captures.load(Ordering::SeqCst), 1);
            assert_eq!(audio["Title"], nothing["Title"]);
            assert_eq!(audio["State"], false);
        }
    }

    #[test]
    fn a_song_of_sucrose_is_known_by_its_app_or_its_process() {
        let asked = AtomicUsize::new(0);
        let own = |pid: u32, bundle: &str| {
            is_own_player(pid, bundle, || {
                asked.fetch_add(1, Ordering::SeqCst);
                vec![41, 42]
            })
        };

        assert!(own(999, "dev.sucrose.Sucrose"), "the app itself");
        assert!(own(999, "dev.sucrose.Sucrose.helper"), "its helpers carry its id");
        assert_eq!(asked.load(Ordering::SeqCst), 0, "the list is not asked");
        for bundle in ["", "com.apple.WebKit.GPU"] {
            assert!(own(41, bundle), "{bundle:?} of a process of Sucrose");
            assert!(!own(7, bundle), "{bundle:?} of another program");
        }
        assert_eq!(asked.load(Ordering::SeqCst), 4);
        for bundle in ["com.apple.Safari", "com.spotify.client", "dev.sucrose.SucroseOther"] {
            assert!(!own(41, bundle), "{bundle}");
        }
        assert_eq!(asked.load(Ordering::SeqCst), 4, "the list is not asked");
    }

    #[test]
    fn a_new_look_reaches_the_gate_of_the_sampler() {
        let fake = FakePermission::new(Some(PermissionState::Granted));
        let (state, _starts, told) = audio_state(&fake);
        let (sample, _release, _take, look) = sampling(state);

        assert!(sample(DataGroup::Audio).is_some());
        fake.say(Some(PermissionState::Denied));
        assert!(sample(DataGroup::Audio).is_some());
        assert_eq!(fake.reads(), 1, "the permission is not read at every reading");
        look();
        assert!(sample(DataGroup::Audio).is_some());
        assert_eq!(fake.reads(), 2, "the look reads it again");
        assert_eq!(
            told.lock().expect("told").last(),
            Some(&Some(PermissionState::Denied)),
            "and tells what it found"
        );
    }

    #[test]
    fn an_answer_on_the_callers_own_stack_ends_no_reading() {
        let fake = FakePermission::new(Some(PermissionState::NotAsked));
        fake.answer_at_once(true);
        let (state, starts, _told) = audio_state(&fake);
        let (sample, _release, _take, _look) = sampling(state);
        let (go, next) = bounded::<()>(1);
        let (done, read) = bounded(1);
        let reader = thread::spawn(move || {
            while next.recv().is_ok() {
                done.send(sample(DataGroup::Audio).is_some()).expect("the test listens");
            }
        });

        go.send(()).expect("the reader listens");
        assert_eq!(
            read.recv_timeout(Duration::from_secs(5)),
            Ok(true),
            "the reading comes back"
        );
        assert_eq!(
            starts.load(Ordering::SeqCst),
            0,
            "the answer is taken by the next reading"
        );
        go.send(()).expect("the reader listens");
        assert_eq!(read.recv_timeout(Duration::from_secs(5)), Ok(true));
        drop(go);
        reader.join().expect("the reader ends");
        assert_eq!(starts.load(Ordering::SeqCst), 1, "the next reading starts the capture");
    }
}
