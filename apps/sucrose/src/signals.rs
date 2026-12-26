//! The worker of the slow signals of the performance rules (D-008, D-23, D-36): the signals that cost a scan or a counter
//! read of the OS and are not announced by an event. Today that is the process list, for the Remote rule (a remote-control
//! tool runs, and on macOS also: somebody controls this Mac through Screen Sharing) and the Virtual rule (a virtual
//! machine or emulator runs), and the processor and graphics loads, for the
//! Processor and Graphic rules (PERF-06), and the power state (on Windows `GetSystemPowerStatus` and the
//! `EnergySaverState` registry value, on macOS the power sources of IOKit and Low Power Mode), for the Battery and
//! Battery saver rules (PERF-08), and the ping and the throughput of one network
//! adapter, for the Network rule (PERF-07).
//!
//! A [`SignalWorker`] exists only while one of its rules is armed. It samples on its own thread and cadence and
//! publishes the latest answer through atomics, which the governor tick copies without ever waiting for the worker; the
//! tick of the service loop never blocks on a process scan or a counter read. Dropping the worker ends and joins its
//! thread.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crossbeam_channel::{RecvTimeoutError, Sender, bounded};
use sucrose_core::process_lists::{matched, remote_tools, virtual_apps};
pub use sucrose_sysinfo::GraphicTarget;
use sucrose_sysinfo::{
    GraphicSampler, Pinger, PowerStatus, ProcessWatch, ProcessorSampler, ThroughputSampler, energy_saver_state,
    power_status,
};

use crate::{
    governor::{NetworkSample, PowerSample},
    modules::module_off,
};

/// How often the loads are read.
pub const LOAD_POLL: Duration = Duration::from_secs(1);

/// How many worker ticks make one process snapshot: every 2 s. The D-36 spike found a non-elevated session may not
/// subscribe to the process start trace, so the watcher takes a snapshot of the processes instead.
const PROCESS_EVERY: u32 = 2;

/// How long a load source that could not be opened is left alone before the next attempt.
const RETRY_AFTER: Duration = Duration::from_secs(30);

/// The name the module logs under.
const MODULE: &str = "process watch";

/// What the log names an incoming Screen Sharing session. "Screen Sharing" alone is the list entry of Apple's viewer, with
/// which this Mac looks at another one.
const SCREEN_SHARING: &str = "incoming Screen Sharing session";

/// The adapters of the platform as the graphics load needs them.
pub fn graphic_targets(adapters: &[sucrose_platform::GpuAdapter]) -> Vec<GraphicTarget> {
    adapters
        .iter()
        .map(|adapter| GraphicTarget {
            name: adapter.name.clone(),
            luid: adapter.luid.clone(),
            vendor_id: adapter.vendor_id,
        })
        .collect()
}

/// The stored form of a load that was not read.
const NO_LOAD: u32 = u32::MAX;

/// What the Network rule measures: the adapter whose throughput counters are read (`None` when the machine has none) and
/// the host that is pinged, which is set only while the ping threshold is above 0 (a ping threshold of 0 sends nothing).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NetworkTarget {
    /// The network adapter in the form of the counter instance names; the stored one, an empty one included, where the
    /// sampler finds the adapter itself ([`sucrose_sysinfo::SAMPLER_FINDS_ADAPTER`]).
    pub adapter: Option<String>,
    /// The legacy host key to ping, `None` when the ping sub-check is off.
    pub ping_host: Option<String>,
}

/// Which slow signals the armed rules need.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Wants {
    /// The Remote rule is armed: look for a tool of the remote list, and on macOS for an incoming session.
    pub remote_tool: bool,
    /// The Virtual rule is armed: look for a program of the virtual list.
    pub virtual_app: bool,
    /// The Processor rule is armed: read the load of the whole processor.
    pub processor: bool,
    /// The Graphic rule is armed and the adapter to measure is known: read its 3D load.
    pub graphic: Option<GraphicTarget>,
    /// The Battery or the Battery saver rule is armed: read the power state.
    pub power: bool,
    /// The Network rule is armed: sample the throughput of the adapter and ping the host.
    pub network: Option<NetworkTarget>,
}

impl Wants {
    /// Whether anything is wanted at all; with nothing no worker exists.
    pub fn any(&self) -> bool {
        self.remote_tool
            || self.virtual_app
            || self.processor
            || self.graphic.is_some()
            || self.power
            || self.network.is_some()
    }

    fn processes(&self) -> bool {
        self.remote_tool || self.virtual_app
    }

    fn loads(&self) -> bool {
        self.processor || self.graphic.is_some()
    }
}

/// The latest answers of the worker.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SlowSignals {
    /// A remote-control tool of the OS's list runs, or somebody controls this Mac through Screen Sharing.
    pub remote_tool: bool,
    /// A virtual machine or emulator program of the OS's list runs.
    pub virtual_app: bool,
    /// The processor load in percent, `None` until it was read.
    pub cpu_load: Option<f32>,
    /// The 3D load of the selected graphics adapter in percent, `None` until it was read.
    pub gpu_load: Option<f32>,
    /// The power state, `None` until it was read or when it could not be.
    pub power: Option<PowerSample>,
    /// The ping and the throughput, `None` until they were read.
    pub network: Option<NetworkSample>,
}

#[derive(Debug)]
struct Shared {
    remote_tool: AtomicBool,
    virtual_app: AtomicBool,
    cpu_load: AtomicU32,
    gpu_load: AtomicU32,
    power: AtomicU32,
    /// A sample is three numbers, so it sits behind a lock that is only ever held to copy it.
    network: Mutex<Option<NetworkSample>>,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            remote_tool: AtomicBool::new(false),
            virtual_app: AtomicBool::new(false),
            cpu_load: AtomicU32::new(NO_LOAD),
            gpu_load: AtomicU32::new(NO_LOAD),
            power: AtomicU32::new(NO_POWER),
            network: Mutex::new(None),
        }
    }
}

/// The stored form of a power state that was not read.
const NO_POWER: u32 = 0;
const POWER_READ: u32 = 1 << 31;
const POWER_BATTERY: u32 = 1 << 0;
const POWER_AC: u32 = 1 << 1;
const POWER_SAVER: u32 = 1 << 2;
const POWER_PERCENT_KNOWN: u32 = 1 << 3;
const POWER_PERCENT_SHIFT: u32 = 8;

/// A power sample in one word, so the governor tick copies it without a lock.
fn pack_power(sample: PowerSample) -> u32 {
    let mut bits = POWER_READ;
    if sample.has_battery {
        bits |= POWER_BATTERY;
    }
    if sample.on_ac {
        bits |= POWER_AC;
    }
    if sample.saver_on {
        bits |= POWER_SAVER;
    }
    if let Some(percent) = sample.percent {
        bits |= POWER_PERCENT_KNOWN | (u32::from(percent) << POWER_PERCENT_SHIFT);
    }
    bits
}

fn unpack_power(bits: u32) -> Option<PowerSample> {
    if bits & POWER_READ == 0 {
        return None;
    }
    Some(PowerSample {
        has_battery: bits & POWER_BATTERY != 0,
        on_ac: bits & POWER_AC != 0,
        percent: (bits & POWER_PERCENT_KNOWN != 0).then_some(((bits >> POWER_PERCENT_SHIFT) & 0xFF) as u8),
        saver_on: bits & POWER_SAVER != 0,
    })
}

fn store_power(slot: &AtomicU32, sample: Option<PowerSample>) {
    slot.store(sample.map_or(NO_POWER, pack_power), Ordering::Relaxed);
}

/// What the rules take from a power status (`GetSystemPowerStatus` on Windows, IOKit and Low Power Mode on macOS) and
/// the `EnergySaverState` registry value `energy_saver` (`None` on macOS): a battery exists, the charger is plugged in,
/// the charge when the OS knows it, and whether battery saver, the Windows 11 Energy Saver (which does not set the flag
/// of the status) or Low Power Mode (which macOS puts in that flag) is on.
pub fn power_sample(status: &PowerStatus, energy_saver: Option<u32>) -> PowerSample {
    PowerSample {
        has_battery: status.present(),
        on_ac: status.on_ac(),
        percent: status.charge_percent(),
        saver_on: status.saving_energy(energy_saver),
    }
}

fn store_load(slot: &AtomicU32, load: Option<f32>) {
    slot.store(load.map_or(NO_LOAD, f32::to_bits), Ordering::Relaxed);
}

fn read_load(slot: &AtomicU32) -> Option<f32> {
    match slot.load(Ordering::Relaxed) {
        NO_LOAD => None,
        bits => Some(f32::from_bits(bits)),
    }
}

/// Gives the names of the running processes, or why they could not be read.
type NameSource = Box<dyn FnMut() -> Result<Vec<String>, String> + Send>;

/// The loads read in one tick; a load that is not wanted or could not be read is `None`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Loads {
    cpu: Option<f32>,
    gpu: Option<f32>,
}

/// Reads the loads of the armed rules once.
type LoadSource = Box<dyn FnMut() -> Loads + Send>;

/// Reads the power state once; `None` when the OS could not say.
type PowerSource = Box<dyn FnMut() -> Option<PowerSample> + Send>;

/// Asks once whether somebody controls this Mac through Screen Sharing; why it could not be told otherwise.
type SessionSource = Box<dyn FnMut() -> Result<bool, String> + Send>;

/// Reads the ping and the throughput once; `None` while the counters are being primed.
type NetworkSource = Box<dyn FnMut() -> Option<NetworkSample> + Send>;

/// What a worker reads: the process names when the Remote or the Virtual rule is armed, the loads when the Processor or
/// the Graphic rule is, the power state when the Battery or the Battery saver rule is, the network when the Network rule
/// is.
struct Sources {
    names: Option<NameSource>,
    loads: Option<LoadSource>,
    power: Option<PowerSource>,
    network: Option<NetworkSource>,
    /// Only on macOS, and only while the Remote rule is armed.
    session: Option<SessionSource>,
}

/// The running worker; none of its lists is looked at unless its rule is armed.
#[derive(Debug)]
pub struct SignalWorker {
    wants: Wants,
    shared: Arc<Shared>,
    /// Dropping it ends the worker's wait.
    stop: Option<Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

impl SignalWorker {
    /// Starts the worker for `wants` on the real sources. Where the OS gives no process list the worker logs that once
    /// and both process signals stay false.
    pub fn start(wants: Wants) -> Self {
        let names: Option<NameSource> = if wants.processes() {
            match ProcessWatch::start() {
                Ok(mut watch) => Some(Box::new(move || watch.names().map_err(|error| error.to_string()))),
                Err(error) => {
                    tracing::warn!(%error, "the process list cannot be read: the Remote and Virtual rules see no tool or program");
                    None
                }
            }
        } else {
            None
        };
        // `cfg!` and not the attribute: the source and its type are used on every OS, and only macOS opens one.
        let session: Option<SessionSource> = (wants.remote_tool && cfg!(target_os = "macos") && names.is_some())
            .then(ProcessWatch::start)
            .and_then(Result::ok)
            .map(|mut watch| {
                Box::new(move || watch.incoming_session().map_err(|error| error.to_string())) as SessionSource
            });
        let loads: Option<LoadSource> = wants.loads().then(|| {
            let mut real = RealLoads::new(&wants);
            Box::new(move || real.read()) as LoadSource
        });
        let power: Option<PowerSource> = wants.power.then(|| {
            let mut failed = false;
            Box::new(move || match power_status() {
                Ok(status) => {
                    failed = false;
                    Some(power_sample(&status, energy_saver_state()))
                }
                Err(error) => {
                    // An unreadable state triggers nothing; the failure is logged once until a read works again.
                    if !failed {
                        failed = true;
                        tracing::warn!(%error, "the power state cannot be read, the Battery rules see nothing");
                    }
                    None
                }
            }) as PowerSource
        });
        let network: Option<NetworkSource> = wants.network.clone().map(|target| {
            let mut real = RealNetwork::new(&target);
            Box::new(move || real.read()) as NetworkSource
        });
        if names.is_none() && loads.is_none() && power.is_none() && network.is_none() {
            return Self::inert(wants);
        }
        Self::spawn(
            wants,
            LOAD_POLL,
            PROCESS_EVERY,
            Sources {
                names,
                loads,
                power,
                network,
                session,
            },
        )
    }

    fn inert(wants: Wants) -> Self {
        Self {
            wants,
            shared: Arc::default(),
            stop: None,
            worker: None,
        }
    }

    fn spawn(wants: Wants, interval: Duration, process_every: u32, sources: Sources) -> Self {
        let shared = Arc::new(Shared::default());
        let (stop, stopped) = bounded::<()>(0);
        let published = Arc::clone(&shared);
        let for_thread = wants.clone();
        let spawned = thread::Builder::new().name("process-watch".to_owned()).spawn(move || {
            run(
                &for_thread,
                &published,
                &stopped,
                interval,
                process_every.max(1),
                sources,
            )
        });
        match spawned {
            Ok(worker) => {
                tracing::info!(
                    name = MODULE,
                    remote = wants.remote_tool,
                    virtual_app = wants.virtual_app,
                    processor = wants.processor,
                    graphic = wants.graphic.is_some(),
                    power = wants.power,
                    network = wants.network.is_some(),
                    "module started"
                );
                Self {
                    wants,
                    shared,
                    stop: Some(stop),
                    worker: Some(worker),
                }
            }
            Err(error) => {
                tracing::error!(%error, "the process watch thread could not start");
                Self::inert(wants)
            }
        }
    }

    /// What this worker was started for.
    pub fn wants(&self) -> Wants {
        self.wants.clone()
    }

    /// The latest answers; a signal that is not wanted is false or unread.
    pub fn latest(&self) -> SlowSignals {
        SlowSignals {
            remote_tool: self.shared.remote_tool.load(Ordering::Relaxed),
            virtual_app: self.shared.virtual_app.load(Ordering::Relaxed),
            cpu_load: read_load(&self.shared.cpu_load),
            gpu_load: read_load(&self.shared.gpu_load),
            power: unpack_power(self.shared.power.load(Ordering::Relaxed)),
            network: *self.shared.network.lock().unwrap_or_else(PoisonError::into_inner),
        }
    }
}

impl Drop for SignalWorker {
    fn drop(&mut self) {
        // Closing the channel wakes the worker at once; the join ends the thread before the module is gone.
        drop(self.stop.take());
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            tracing::error!("the process watch thread panicked");
        }
        module_off(MODULE);
    }
}

/// One load source of the real reader: the sampler once it could be opened, and when an attempt failed.
struct Slot<T> {
    sampler: Option<T>,
    failed: Option<Instant>,
    /// The sampler was opened this tick: its first reading only primes the counters and is not a load.
    fresh: bool,
}

impl<T> Slot<T> {
    fn new() -> Self {
        Self {
            sampler: None,
            failed: None,
            fresh: false,
        }
    }

    fn may_open(&self) -> bool {
        self.sampler.is_none() && self.failed.is_none_or(|at| at.elapsed() >= RETRY_AFTER)
    }
}

/// The real load source: the PDH samplers exist only for the loads that are wanted, are opened on the worker's thread and
/// go with the worker.
struct RealLoads {
    processor: Option<Slot<ProcessorSampler>>,
    graphic: Option<(GraphicTarget, Slot<GraphicSampler>)>,
}

impl RealLoads {
    fn new(wants: &Wants) -> Self {
        Self {
            processor: wants.processor.then(Slot::new),
            graphic: wants.graphic.clone().map(|target| (target, Slot::new())),
        }
    }

    fn read(&mut self) -> Loads {
        Loads {
            cpu: self.processor.as_mut().and_then(Self::cpu),
            gpu: self.graphic.as_mut().and_then(|(target, slot)| Self::gpu(target, slot)),
        }
    }

    fn cpu(slot: &mut Slot<ProcessorSampler>) -> Option<f32> {
        if slot.may_open() {
            match ProcessorSampler::new() {
                Ok(sampler) => {
                    slot.sampler = Some(sampler);
                    slot.failed = None;
                    slot.fresh = true;
                }
                Err(error) => {
                    tracing::warn!(%error, "the processor load cannot be read, the Processor rule sees no load");
                    slot.failed = Some(Instant::now());
                }
            }
        }
        let sampler = slot.sampler.as_mut()?;
        if std::mem::take(&mut slot.fresh) {
            return None;
        }
        // The group is built and dropped; only the load of the whole processor is wanted here.
        let _ = sampler.sample();
        Some(sampler.now())
    }

    fn gpu(target: &GraphicTarget, slot: &mut Slot<GraphicSampler>) -> Option<f32> {
        if slot.may_open() {
            match GraphicSampler::new(&target.luid, &target.name, target.vendor_id) {
                Ok(sampler) => {
                    slot.sampler = Some(sampler);
                    slot.failed = None;
                    slot.fresh = true;
                }
                Err(error) => {
                    tracing::warn!(%error, adapter = %target.name, "the graphics load cannot be read, the Graphic rule sees no load");
                    slot.failed = Some(Instant::now());
                }
            }
        }
        let sampler = slot.sampler.as_mut()?;
        if std::mem::take(&mut slot.fresh) {
            return None;
        }
        match sampler.load() {
            Ok(load) => {
                tracing::debug!(adapter = %target.name, load, instances = sampler.instances(), "graphics load sampled");
                Some(load)
            }
            Err(error) => {
                // The query is opened again after the pause.
                tracing::warn!(%error, adapter = %target.name, "the graphics load could not be read");
                slot.sampler = None;
                slot.failed = Some(Instant::now());
                None
            }
        }
    }
}

/// The real network source: the throughput counters of the adapter and the pinger exist only for what the rule needs, are
/// opened on the worker's thread and go with the worker.
struct RealNetwork {
    adapter: Option<String>,
    throughput: Slot<ThroughputSampler>,
    pinger: Option<Pinger>,
}

impl RealNetwork {
    fn new(target: &NetworkTarget) -> Self {
        let pinger = target.ping_host.as_deref().and_then(|host| match Pinger::start(host) {
            Ok(pinger) => Some(pinger),
            Err(error) => {
                tracing::warn!(%error, "the ping cannot be sent, the Network rule sees no ping");
                None
            }
        });
        Self {
            adapter: target.adapter.clone(),
            throughput: Slot::new(),
            pinger,
        }
    }

    /// The bytes per second sent and received; `None` while the counters are being primed, 0 and 0 for an adapter that
    /// cannot be read (it then never triggers and always recovers).
    fn bytes(&mut self) -> Option<(f64, f64)> {
        let Some(adapter) = self.adapter.as_deref() else {
            return Some((0.0, 0.0));
        };
        let slot = &mut self.throughput;
        if slot.may_open() {
            match ThroughputSampler::new(adapter) {
                Ok(sampler) => {
                    slot.sampler = Some(sampler);
                    slot.failed = None;
                    slot.fresh = true;
                }
                Err(error) => {
                    tracing::warn!(%error, %adapter, "the network throughput cannot be read, the Network rule sees no traffic");
                    slot.failed = Some(Instant::now());
                }
            }
        }
        let Some(sampler) = slot.sampler.as_mut() else {
            return Some((0.0, 0.0));
        };
        if std::mem::take(&mut slot.fresh) {
            return None;
        }
        match sampler.read() {
            Ok((sent, received)) => Some((f64::from(sent), f64::from(received))),
            Err(error) => {
                // The query is opened again after the pause.
                tracing::warn!(%error, %adapter, "the network throughput could not be read");
                slot.sampler = None;
                slot.failed = Some(Instant::now());
                Some((0.0, 0.0))
            }
        }
    }

    fn read(&mut self) -> Option<NetworkSample> {
        let (upload_bps, download_bps) = self.bytes()?;
        // A host that did not answer is an unknown ping, never a ping of 0.
        let ping_ms = self
            .pinger
            .as_ref()
            .and_then(Pinger::latest)
            .and_then(|reading| reading.sent)
            .filter(sucrose_sysinfo::PingSend::answered)
            .and_then(|sent| u64::try_from(sent.round_trip).ok());
        Some(NetworkSample {
            ping_ms,
            upload_bps,
            download_bps,
        })
    }
}

/// The name of the list entry that matched last, so a log line is written when it changes and never per sample.
#[derive(Default)]
struct LastMatch(Option<&'static str>);

impl LastMatch {
    /// Records `now` and returns whether it is a new entry; only a list entry or [`SCREEN_SHARING`] is ever passed in.
    fn changed(&mut self, now: Option<&'static str>) -> bool {
        let changed = self.0 != now;
        self.0 = now;
        changed
    }
}

fn run(
    wants: &Wants,
    shared: &Shared,
    stopped: &crossbeam_channel::Receiver<()>,
    interval: Duration,
    process_every: u32,
    mut sources: Sources,
) {
    let mut remote = LastMatch::default();
    let mut virtual_app = LastMatch::default();
    let mut failed = false;
    let mut session_failed = false;
    let mut last_power: Option<PowerSample> = None;
    let mut tick = 0_u32;
    loop {
        if let Some(source) = sources.names.as_mut()
            && tick.is_multiple_of(process_every)
        {
            // Asked only while the Remote rule is armed; one that cannot be told leaves the answer of the list as it is.
            let session = match sources.session.as_mut().filter(|_| wants.remote_tool) {
                Some(session) => match session() {
                    Ok(running) => {
                        session_failed = false;
                        running.then_some(SCREEN_SHARING)
                    }
                    Err(error) => {
                        if !session_failed {
                            session_failed = true;
                            tracing::warn!(%error, "cannot tell an incoming Screen Sharing session");
                        }
                        None
                    }
                },
                None => None,
            };
            match source() {
                Ok(names) => {
                    failed = false;
                    let names = names.iter().map(String::as_str);
                    let remote_now = if wants.remote_tool {
                        matched(names.clone(), remote_tools(std::env::consts::OS)).or(session)
                    } else {
                        None
                    };
                    let virtual_now = if wants.virtual_app {
                        matched(names, virtual_apps(std::env::consts::OS))
                    } else {
                        None
                    };
                    if remote.changed(remote_now) {
                        match remote_now {
                            Some(name) => tracing::info!(name, "remote tool matched"),
                            None => tracing::info!("remote tool gone"),
                        }
                    }
                    if virtual_app.changed(virtual_now) {
                        match virtual_now {
                            Some(name) => tracing::info!(name, "virtual app matched"),
                            None => tracing::info!("virtual app gone"),
                        }
                    }
                    shared.remote_tool.store(remote_now.is_some(), Ordering::Relaxed);
                    shared.virtual_app.store(virtual_now.is_some(), Ordering::Relaxed);
                }
                Err(error) => {
                    // An unreadable list matches nothing; the failure is logged once until a read works again.
                    if !failed {
                        failed = true;
                        tracing::warn!(%error, "the process list could not be read");
                    }
                    if remote.changed(session)
                        && let Some(name) = session
                    {
                        tracing::info!(name, "remote tool matched");
                    }
                    virtual_app.changed(None);
                    shared.remote_tool.store(session.is_some(), Ordering::Relaxed);
                    shared.virtual_app.store(false, Ordering::Relaxed);
                }
            }
        }
        if let Some(source) = sources.loads.as_mut() {
            let loads = source();
            store_load(&shared.cpu_load, loads.cpu);
            store_load(&shared.gpu_load, loads.gpu);
        }
        if let Some(source) = sources.power.as_mut() {
            let sample = source();
            if sample != last_power {
                match sample {
                    Some(power) => tracing::info!(
                        battery = power.has_battery,
                        ac = power.on_ac,
                        percent = ?power.percent,
                        saver = power.saver_on,
                        "power sampled"
                    ),
                    None => tracing::info!("power gone"),
                }
                last_power = sample;
            }
            store_power(&shared.power, sample);
        }
        if let Some(source) = sources.network.as_mut() {
            let sample = source();
            if let Some(sample) = sample {
                tracing::debug!(
                    ping = ?sample.ping_ms,
                    up = sample.upload_bps,
                    down = sample.download_bps,
                    "network sampled"
                );
            }
            *shared.network.lock().unwrap_or_else(PoisonError::into_inner) = sample;
        }
        tick = tick.wrapping_add(1);
        match stopped.recv_timeout(interval) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc, Mutex, PoisonError,
            atomic::{AtomicU32, Ordering},
        },
        time::{Duration, Instant},
    };

    use sucrose_sysinfo::PowerStatus;

    use super::{
        GraphicTarget, LoadSource, Loads, NetworkSample, NetworkTarget, PowerSample, Shared, SignalWorker, SlowSignals,
        Sources, Wants, pack_power, power_sample, run, unpack_power,
    };

    const FAST: Duration = Duration::from_millis(10);

    /// How long a test waits for the worker. A starved runner stretches each FAST tick many times over, so the
    /// tests wait for what they count instead of counting inside a fixed window.
    const PATIENCE: Duration = Duration::from_secs(5);

    /// Polls `done` until it holds or PATIENCE has passed, and says whether it held.
    fn eventually(mut done: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if done() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    type Names = Arc<Mutex<Result<Vec<String>, String>>>;

    fn names(list: &[&str]) -> Names {
        Arc::new(Mutex::new(Ok(list.iter().map(|name| (*name).to_owned()).collect())))
    }

    fn set(names: &Names, list: Result<Vec<&str>, &str>) {
        *names.lock().unwrap_or_else(PoisonError::into_inner) = list
            .map(|list| list.into_iter().map(str::to_owned).collect())
            .map_err(str::to_owned);
    }

    fn worker(wants: Wants, names: &Names) -> SignalWorker {
        counted_worker(wants, names).0
    }

    /// `worker`, and how many times it has read the list so far.
    fn counted_worker(wants: Wants, names: &Names) -> (SignalWorker, Arc<AtomicU32>) {
        let names = Arc::clone(names);
        let reads = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&reads);
        let worker = SignalWorker::spawn(
            wants,
            FAST,
            1,
            Sources {
                names: Some(Box::new(move || {
                    // Release: a test that sees this read also sees what the passes before it published.
                    counted.fetch_add(1, Ordering::Release);
                    names.lock().unwrap_or_else(PoisonError::into_inner).clone()
                })),
                loads: None,
                power: None,
                network: None,
                session: None,
            },
        );
        (worker, reads)
    }

    /// Waits until the worker has finished a whole pass (it has begun the next one), so an absence asserted next
    /// was looked for and is not merely not reached yet.
    fn a_pass_finished(reads: &AtomicU32) -> bool {
        eventually(|| reads.load(Ordering::Acquire) >= 2)
    }

    /// The process names the tests make up, each on the list of the OS they run on: macOS has no extensions and leaves
    /// VBoxSVC out.
    const fn on_this_os(windows: &'static str, macos: &'static str) -> &'static str {
        if cfg!(target_os = "macos") { macos } else { windows }
    }

    const ANYDESK: &str = on_this_os("AnyDesk.exe", "/Applications/AnyDesk.app/Contents/MacOS/AnyDesk");
    const VBOX: &str = on_this_os(
        "VBoxSVC.exe",
        "/Applications/VirtualBox.app/Contents/MacOS/VBoxHeadless",
    );
    const VMWARE: &str = on_this_os(
        "vmware.exe",
        "/Applications/VMware Fusion.app/Contents/Library/vmware-vmx",
    );

    fn both() -> Wants {
        Wants {
            remote_tool: true,
            virtual_app: true,
            ..Wants::default()
        }
    }

    fn wait_for(worker: &SignalWorker, wanted: SlowSignals) -> bool {
        eventually(|| worker.latest() == wanted)
    }

    #[test]
    fn a_remote_tool_and_a_virtual_program_are_told_apart() {
        let list = names(&["explorer.exe", ANYDESK]);
        let worker = worker(both(), &list);
        assert!(wait_for(
            &worker,
            SlowSignals {
                remote_tool: true,
                virtual_app: false,
                ..SlowSignals::default()
            }
        ));
        set(&list, Ok(vec!["explorer.exe", VBOX]));
        assert!(wait_for(
            &worker,
            SlowSignals {
                remote_tool: false,
                virtual_app: true,
                ..SlowSignals::default()
            }
        ));
        set(&list, Ok(vec!["explorer.exe"]));
        assert!(wait_for(&worker, SlowSignals::default()));
    }

    /// The messages of the events the capturing thread logs, each with its `name` field.
    #[derive(Clone, Default)]
    struct Messages(Arc<Mutex<Vec<String>>>);

    impl Messages {
        fn count(&self, wanted: &str) -> usize {
            let lines = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            lines.iter().filter(|line| line.contains(wanted)).count()
        }
    }

    struct Line(String);

    impl tracing::field::Visit for Line {
        fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
            use std::fmt::Write as _;

            let _ = write!(self.0, "{}={value:?} ", field.name());
        }
    }

    impl tracing::Subscriber for Messages {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }

        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }

        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

        fn event(&self, event: &tracing::Event<'_>) {
            let mut line = Line(String::new());
            event.record(&mut line);
            self.0.lock().unwrap_or_else(PoisonError::into_inner).push(line.0);
        }

        fn enter(&self, _: &tracing::span::Id) {}

        fn exit(&self, _: &tracing::span::Id) {}
    }

    /// Runs the worker's loop on this thread for `passes` passes over `list`, the session source answering with
    /// `answer`, and returns what it published, what it logged and how often the source was asked.
    fn session_passes(
        wants: Wants,
        list: &'static [&'static str],
        passes: u32,
        answer: fn(u32) -> Result<bool, String>,
    ) -> (bool, Messages, u32) {
        let (stop, stopped) = crossbeam_channel::bounded::<()>(0);
        let mut stop = Some(stop);
        let mut read = 0;
        let asked = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&asked);
        let sources = Sources {
            names: Some(Box::new(move || {
                read += 1;
                // Closing the channel ends the loop after this pass.
                if read == passes {
                    stop.take();
                }
                Ok(list.iter().map(|name| (*name).to_owned()).collect())
            })),
            loads: None,
            power: None,
            network: None,
            session: Some(Box::new(move || answer(counted.fetch_add(1, Ordering::Relaxed) + 1))),
        };
        let shared = Shared::default();
        let messages = Messages::default();
        crate::test_log::with_subscriber(messages.clone(), || {
            run(&wants, &shared, &stopped, Duration::from_millis(1), 1, sources);
        });
        (
            shared.remote_tool.load(Ordering::Relaxed),
            messages,
            asked.load(Ordering::Relaxed),
        )
    }

    #[test]
    fn the_screen_sharing_session_counts_as_a_remote_tool() {
        let remote_only = || Wants {
            remote_tool: true,
            ..Wants::default()
        };

        // A session and no matching name: a remote tool, named once and not as Apple's viewer.
        let (remote_tool, log, asked) = session_passes(remote_only(), &["finder"], 3, |_| Ok(true));
        assert!(remote_tool);
        assert_eq!(asked, 3);
        assert_eq!(
            log.count("remote tool matched name=\"incoming Screen Sharing session\""),
            1
        );

        // No session and no matching name.
        let (remote_tool, _, _) = session_passes(remote_only(), &["finder"], 3, |_| Ok(false));
        assert!(!remote_tool);

        // With only the Virtual rule armed the source is never asked.
        let virtual_only = Wants {
            virtual_app: true,
            ..Wants::default()
        };
        let (remote_tool, _, asked) = session_passes(virtual_only, &["finder"], 3, |_| Ok(true));
        assert!(!remote_tool);
        assert_eq!(asked, 0);

        // A source that fails leaves the answer of the list as it is, and is reported once.
        let failing = |_| Err("the layout is not known".to_owned());
        let (remote_tool, log, asked) = session_passes(remote_only(), &["anydesk.exe", "AnyDesk"], 4, failing);
        assert!(remote_tool, "the list still counts");
        assert_eq!(asked, 4);
        assert_eq!(log.count("cannot tell an incoming Screen Sharing session"), 1);
        let (remote_tool, _, _) = session_passes(remote_only(), &["finder"], 2, failing);
        assert!(!remote_tool);
    }

    #[test]
    fn a_list_that_is_not_wanted_is_never_looked_at() {
        let list = names(&[ANYDESK, VMWARE]);
        let remote_only = worker(
            Wants {
                remote_tool: true,
                virtual_app: false,
                ..Wants::default()
            },
            &list,
        );
        assert!(wait_for(
            &remote_only,
            SlowSignals {
                remote_tool: true,
                virtual_app: false,
                ..SlowSignals::default()
            }
        ));
        let virtual_only = worker(
            Wants {
                remote_tool: false,
                virtual_app: true,
                ..Wants::default()
            },
            &list,
        );
        assert!(wait_for(
            &virtual_only,
            SlowSignals {
                remote_tool: false,
                virtual_app: true,
                ..SlowSignals::default()
            }
        ));
    }

    #[test]
    fn an_unreadable_list_matches_nothing() {
        let list = names(&[ANYDESK]);
        let worker = worker(both(), &list);
        assert!(wait_for(
            &worker,
            SlowSignals {
                remote_tool: true,
                virtual_app: false,
                ..SlowSignals::default()
            }
        ));
        set(&list, Err("access denied"));
        assert!(wait_for(&worker, SlowSignals::default()));
    }

    #[test]
    fn an_empty_list_matches_nothing() {
        let list = names(&[]);
        let (worker, reads) = counted_worker(both(), &list);
        assert!(a_pass_finished(&reads), "the worker never finished a pass");
        assert_eq!(worker.latest(), SlowSignals::default());
    }

    #[test]
    fn dropping_the_worker_ends_its_thread() {
        let list = names(&[ANYDESK]);
        let worker = worker(both(), &list);
        assert_eq!(worker.wants(), both());
        // The join inside drop returns only when the thread has ended; a hang here fails the test run.
        drop(worker);
    }

    #[test]
    fn nothing_wanted_is_nothing() {
        assert!(!Wants::default().any());
        assert!(both().any());
        assert!(
            Wants {
                processor: true,
                ..Wants::default()
            }
            .any()
        );
        assert!(
            Wants {
                graphic: Some(adapter()),
                ..Wants::default()
            }
            .any()
        );
    }

    fn adapter() -> GraphicTarget {
        GraphicTarget {
            name: "Test GPU".to_owned(),
            luid: "0x0_0x1".to_owned(),
            vendor_id: 0x10DE,
        }
    }

    fn load_worker(wants: Wants, source: LoadSource) -> SignalWorker {
        SignalWorker::spawn(
            wants,
            FAST,
            1,
            Sources {
                names: None,
                loads: Some(source),
                power: None,
                network: None,
                session: None,
            },
        )
    }

    #[test]
    fn the_loads_are_published_and_an_unread_load_stays_unknown() {
        let wants = Wants {
            processor: true,
            graphic: Some(adapter()),
            ..Wants::default()
        };
        let mut ticks = 0_u32;
        let worker = load_worker(
            wants,
            Box::new(move || {
                ticks += 1;
                // The first tick reads nothing (the counters are being primed), then both loads.
                if ticks == 1 {
                    Loads::default()
                } else {
                    Loads {
                        cpu: Some(42.5),
                        gpu: Some(7.0),
                    }
                }
            }),
        );
        assert!(wait_for(
            &worker,
            SlowSignals {
                cpu_load: Some(42.5),
                gpu_load: Some(7.0),
                ..SlowSignals::default()
            }
        ));
    }

    fn power_worker(source: super::PowerSource) -> SignalWorker {
        SignalWorker::spawn(
            Wants {
                power: true,
                ..Wants::default()
            },
            FAST,
            1,
            Sources {
                names: None,
                loads: None,
                power: Some(source),
                network: None,
                session: None,
            },
        )
    }

    fn battery(on_ac: bool, percent: Option<u8>, saver_on: bool) -> PowerSample {
        PowerSample {
            has_battery: true,
            on_ac,
            percent,
            saver_on,
        }
    }

    #[test]
    fn the_power_state_is_published_and_an_unread_one_stays_unknown() {
        assert!(
            Wants {
                power: true,
                ..Wants::default()
            }
            .any()
        );
        let mut reads = 0_u32;
        let worker = power_worker(Box::new(move || {
            reads += 1;
            // The first reading fails, then the machine runs on the battery.
            (reads > 1).then(|| battery(false, Some(37), true))
        }));
        assert!(wait_for(
            &worker,
            SlowSignals {
                power: Some(battery(false, Some(37), true)),
                ..SlowSignals::default()
            }
        ));
    }

    #[test]
    fn a_power_sample_survives_the_word_it_is_stored_in() {
        assert_eq!(unpack_power(0), None, "nothing stored is nothing read");
        for has_battery in [false, true] {
            for on_ac in [false, true] {
                for saver_on in [false, true] {
                    for percent in [None, Some(0), Some(1), Some(50), Some(100), Some(255)] {
                        let sample = PowerSample {
                            has_battery,
                            on_ac,
                            percent,
                            saver_on,
                        };
                        assert_eq!(unpack_power(pack_power(sample)), Some(sample));
                    }
                }
            }
        }
    }

    #[test]
    fn the_rules_take_the_battery_the_charger_the_charge_and_the_saver_from_the_status() {
        let status = |ac_line, flag, percent, saver| PowerStatus::from_raw(ac_line, flag, percent, saver, 600, 3600);

        assert_eq!(
            power_sample(&status(0, 2, 18, 1), Some(2)),
            battery(false, Some(18), true)
        );
        assert_eq!(
            power_sample(&status(1, 9, 80, 0), Some(2)),
            battery(true, Some(80), false)
        );
        assert_eq!(power_sample(&status(1, 9, 80, 0), None), battery(true, Some(80), false));
        // The Windows 11 Energy Saver (build 26300): the flag stays 0 and only EnergySaverState says on.
        assert_eq!(
            power_sample(&status(1, 9, 100, 0), Some(1)),
            battery(true, Some(100), true)
        );
        assert_eq!(
            power_sample(&status(0, 1, 60, 0), Some(1)),
            battery(false, Some(60), true)
        );
        assert_eq!(
            power_sample(&status(0, 1, 255, 0), None),
            battery(false, None, false),
            "an unknown charge stays unknown"
        );
        assert!(
            !power_sample(&status(1, 128, 255, 0), None).has_battery,
            "a desktop PC has no battery"
        );
        // macOS: Low Power Mode arrives as the raw saver flag of the status, and there is no registry value.
        assert_eq!(
            power_sample(&status(0, 0, 55, 1), None),
            battery(false, Some(55), true),
            "a MacBook on its battery in Low Power Mode"
        );
        assert!(
            !power_sample(&status(1, 128, 255, 1), None).has_battery,
            "a Mac without a battery stays without one in Low Power Mode"
        );
    }

    #[test]
    fn a_worker_without_a_process_source_never_reports_a_process() {
        let worker = load_worker(
            Wants {
                processor: true,
                ..Wants::default()
            },
            Box::new(|| Loads {
                cpu: Some(10.0),
                gpu: None,
            }),
        );
        assert!(wait_for(
            &worker,
            SlowSignals {
                cpu_load: Some(10.0),
                ..SlowSignals::default()
            }
        ));
    }

    #[test]
    fn the_process_list_is_read_every_nth_tick_and_the_loads_every_tick() {
        let reads = Arc::new(Mutex::new((0_u32, 0_u32)));
        let (name_reads, load_reads) = (Arc::clone(&reads), Arc::clone(&reads));
        let worker = SignalWorker::spawn(
            Wants {
                remote_tool: true,
                processor: true,
                ..Wants::default()
            },
            FAST,
            3,
            Sources {
                names: Some(Box::new(move || {
                    name_reads.lock().unwrap_or_else(PoisonError::into_inner).0 += 1;
                    Ok(Vec::new())
                })),
                loads: Some(Box::new(move || {
                    load_reads.lock().unwrap_or_else(PoisonError::into_inner).1 += 1;
                    Loads::default()
                })),
                power: None,
                network: None,
                session: None,
            },
        );
        let count = || *reads.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(eventually(|| count().1 >= 6), "loads {}", count().1);
        drop(worker);
        // Counted after the join, so every pass is whole; the ratio is per pass and needs no clock.
        let (names, loads) = count();
        assert!(loads >= 6, "loads {loads}");
        assert!(names >= 2 && names * 2 <= loads + 3, "names {names} loads {loads}");
    }

    fn network_worker(source: super::NetworkSource) -> SignalWorker {
        SignalWorker::spawn(
            Wants {
                network: Some(NetworkTarget {
                    adapter: Some("Ethernet".to_owned()),
                    ping_host: Some("Bing".to_owned()),
                }),
                ..Wants::default()
            },
            FAST,
            1,
            Sources {
                names: None,
                loads: None,
                power: None,
                network: Some(source),
                session: None,
            },
        )
    }

    fn traffic(ping_ms: Option<u64>, upload_bps: f64, download_bps: f64) -> NetworkSample {
        NetworkSample {
            ping_ms,
            upload_bps,
            download_bps,
        }
    }

    #[test]
    fn the_network_sample_is_published_and_stays_unknown_while_the_counters_are_primed() {
        assert!(
            Wants {
                network: Some(NetworkTarget::default()),
                ..Wants::default()
            }
            .any()
        );
        let mut reads = 0_u32;
        let worker = network_worker(Box::new(move || {
            reads += 1;
            // The first reading only primes the counters, then the ping answers once and is lost after.
            match reads {
                1 => None,
                2 => Some(traffic(Some(23), 1500.0, 250_000.0)),
                _ => Some(traffic(None, 0.0, 0.0)),
            }
        }));
        assert!(wait_for(
            &worker,
            SlowSignals {
                network: Some(traffic(None, 0.0, 0.0)),
                ..SlowSignals::default()
            }
        ));
    }

    #[test]
    fn a_worker_without_a_network_source_never_reports_a_sample() {
        let list = names(&["explorer.exe"]);
        let (worker, reads) = counted_worker(both(), &list);
        assert!(a_pass_finished(&reads), "the worker never finished a pass");
        assert_eq!(worker.latest().network, None);
    }

    #[test]
    fn the_network_source_is_read_every_tick() {
        let reads = Arc::new(Mutex::new(0_u32));
        let counted = Arc::clone(&reads);
        let worker = network_worker(Box::new(move || {
            *counted.lock().unwrap_or_else(PoisonError::into_inner) += 1;
            Some(traffic(Some(5), 1.0, 2.0))
        }));
        let read = || *reads.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(eventually(|| read() >= 6), "reads {}", read());
        drop(worker);
    }
}
