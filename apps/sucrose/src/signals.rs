//! The worker of the slow signals of the performance rules (D-008, D-23, D-36): the signals that cost a scan or a counter
//! read of the OS and are not announced by an event. Today that is the process list, for the Remote rule (a remote-control
//! tool runs) and the Virtual rule (a virtual machine or emulator runs), and the processor and graphics loads, for the
//! Processor and Graphic rules (PERF-06).
//!
//! A [`SignalWorker`] exists only while one of its rules is armed. It samples on its own thread and cadence and
//! publishes the latest answer through atomics, which the governor tick copies without ever waiting for the worker; the
//! tick of the service loop never blocks on a process scan or a counter read. Dropping the worker ends and joins its
//! thread.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crossbeam_channel::{RecvTimeoutError, Sender, bounded};
use sucrose_core::process_lists::{REMOTE_TOOLS, VIRTUAL_APPS, matched};
pub use sucrose_sysinfo::GraphicTarget;
use sucrose_sysinfo::{GraphicSampler, ProcessWatch, ProcessorSampler};

use crate::modules::module_off;

/// How often the loads are read.
pub const LOAD_POLL: Duration = Duration::from_secs(1);

/// How many worker ticks make one process snapshot: every 2 s. The D-36 spike found a non-elevated session may not
/// subscribe to the process start trace, so the watcher takes a snapshot of the processes instead.
const PROCESS_EVERY: u32 = 2;

/// How long a load source that could not be opened is left alone before the next attempt.
const RETRY_AFTER: Duration = Duration::from_secs(30);

/// The name the module logs under.
const MODULE: &str = "process watch";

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

/// Which slow signals the armed rules need.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Wants {
    /// The Remote rule is armed: look for a tool of the remote list.
    pub remote_tool: bool,
    /// The Virtual rule is armed: look for a program of the virtual list.
    pub virtual_app: bool,
    /// The Processor rule is armed: read the load of the whole processor.
    pub processor: bool,
    /// The Graphic rule is armed and the adapter to measure is known: read its 3D load.
    pub graphic: Option<GraphicTarget>,
}

impl Wants {
    /// Whether anything is wanted at all; with nothing no worker exists.
    pub fn any(&self) -> bool {
        self.remote_tool || self.virtual_app || self.processor || self.graphic.is_some()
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
    /// A remote-control tool of the legacy list runs.
    pub remote_tool: bool,
    /// A virtual machine or emulator program of the legacy list runs.
    pub virtual_app: bool,
    /// The processor load in percent, `None` until it was read.
    pub cpu_load: Option<f32>,
    /// The 3D load of the selected graphics adapter in percent, `None` until it was read.
    pub gpu_load: Option<f32>,
}

#[derive(Debug)]
struct Shared {
    remote_tool: AtomicBool,
    virtual_app: AtomicBool,
    cpu_load: AtomicU32,
    gpu_load: AtomicU32,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            remote_tool: AtomicBool::new(false),
            virtual_app: AtomicBool::new(false),
            cpu_load: AtomicU32::new(NO_LOAD),
            gpu_load: AtomicU32::new(NO_LOAD),
        }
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

/// What a worker reads: the process names when the Remote or the Virtual rule is armed, the loads when the Processor or
/// the Graphic rule is.
struct Sources {
    names: Option<NameSource>,
    loads: Option<LoadSource>,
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
        let loads: Option<LoadSource> = wants.loads().then(|| {
            let mut real = RealLoads::new(&wants);
            Box::new(move || real.read()) as LoadSource
        });
        if names.is_none() && loads.is_none() {
            return Self::inert(wants);
        }
        Self::spawn(wants, LOAD_POLL, PROCESS_EVERY, Sources { names, loads })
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

/// The name of the list entry that matched last, so a log line is written when it changes and never per sample.
#[derive(Default)]
struct LastMatch(Option<&'static str>);

impl LastMatch {
    /// Records `now` and returns whether it is a new entry; only a list entry is ever passed in.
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
    let mut tick = 0_u32;
    loop {
        if let Some(source) = sources.names.as_mut()
            && tick.is_multiple_of(process_every)
        {
            match source() {
                Ok(names) => {
                    failed = false;
                    let names = names.iter().map(String::as_str);
                    let remote_now = if wants.remote_tool {
                        matched(names.clone(), REMOTE_TOOLS)
                    } else {
                        None
                    };
                    let virtual_now = if wants.virtual_app {
                        matched(names, VIRTUAL_APPS)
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
                    remote.changed(None);
                    virtual_app.changed(None);
                    shared.remote_tool.store(false, Ordering::Relaxed);
                    shared.virtual_app.store(false, Ordering::Relaxed);
                }
            }
        }
        if let Some(source) = sources.loads.as_mut() {
            let loads = source();
            store_load(&shared.cpu_load, loads.cpu);
            store_load(&shared.gpu_load, loads.gpu);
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
        sync::{Arc, Mutex, PoisonError},
        time::{Duration, Instant},
    };

    use super::{GraphicTarget, LoadSource, Loads, SignalWorker, SlowSignals, Sources, Wants};

    const FAST: Duration = Duration::from_millis(10);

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
        let names = Arc::clone(names);
        SignalWorker::spawn(
            wants,
            FAST,
            1,
            Sources {
                names: Some(Box::new(move || {
                    names.lock().unwrap_or_else(PoisonError::into_inner).clone()
                })),
                loads: None,
            },
        )
    }

    fn both() -> Wants {
        Wants {
            remote_tool: true,
            virtual_app: true,
            ..Wants::default()
        }
    }

    fn wait_for(worker: &SignalWorker, wanted: SlowSignals) -> bool {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if worker.latest() == wanted {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn a_remote_tool_and_a_virtual_program_are_told_apart() {
        let list = names(&["explorer.exe", "AnyDesk.exe"]);
        let worker = worker(both(), &list);
        assert!(wait_for(
            &worker,
            SlowSignals {
                remote_tool: true,
                virtual_app: false,
                ..SlowSignals::default()
            }
        ));
        set(&list, Ok(vec!["explorer.exe", "VBoxSVC.exe"]));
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

    #[test]
    fn a_list_that_is_not_wanted_is_never_looked_at() {
        let list = names(&["anydesk.exe", "vmware.exe"]);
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
        let list = names(&["anydesk.exe"]);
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
        let worker = worker(both(), &list);
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(worker.latest(), SlowSignals::default());
    }

    #[test]
    fn dropping_the_worker_ends_its_thread() {
        let list = names(&["anydesk.exe"]);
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
            },
        );
        std::thread::sleep(Duration::from_millis(200));
        drop(worker);
        let (names, loads) = *reads.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(loads >= 6, "loads {loads}");
        assert!(names >= 2 && names * 2 <= loads + 3, "names {names} loads {loads}");
    }
}
